use std::fs::File;
use std::io::Read;
use std::os::fd::FromRawFd;
use std::sync::{Mutex, PoisonError};

use herdr_frontend::link::{Opened, Upload};
use herdr_frontend_mobile::files::{MAX_BYTES, Picture, jpeg_that_fits};
use herdr_frontend_mobile::session::Waiting;
use jni::objects::{GlobalRef, JByteArray, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

use crate::files::{self, Kind};
use crate::host::Target;
use crate::native::{settled, text_of, wake_from_any_thread};

static READ: Mutex<Vec<Waiting>> = Mutex::new(Vec::new());

fn done() -> std::sync::MutexGuard<'static, Vec<Waiting>> {
    READ.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn take_read() -> Vec<Waiting> {
    std::mem::take(&mut *done())
}

pub fn read(vm: JavaVM, attachments: GlobalRef, target: Target, uris: Vec<String>, images: bool) {
    let spawned = std::thread::Builder::new()
        .name("android-files".into())
        .spawn(move || {
            let read = match vm.attach_current_thread() {
                Ok(mut env) => read_all(&mut env, &vm, &attachments, target, &uris, images),
                Err(e) => return eprintln!("horde: can't read the picked files: {e}"),
            };
            done().extend(read);
            wake_from_any_thread();
        });
    if let Err(e) = spawned {
        eprintln!("horde: can't read the picked files: {e}");
    }
}

fn read_all(
    env: &mut JNIEnv,
    vm: &JavaVM,
    attachments: &GlobalRef,
    target: Target,
    uris: &[String],
    images: bool,
) -> Vec<Waiting> {
    let Target { address, era } = target;
    let mut uploads = Vec::new();
    let mut waiting = Vec::new();
    for uri in uris {
        let read = env.with_local_frame(16, |env| {
            let uri = env.new_string(uri)?;
            Ok::<_, jni::errors::Error>(upload(env, vm, attachments, &uri, images))
        });
        match read {
            Ok(Ok(upload)) => uploads.extend(upload),
            Ok(Err(name)) => waiting.push(Waiting::Toast {
                era,
                title: format!("Couldn't send {name}"),
                body: "It can't be read".to_owned(),
            }),
            Err(e) => eprintln!("horde: can't read a picked file: {e}"),
        }
    }
    if !uploads.is_empty() {
        waiting.push(Waiting::Files {
            era,
            address,
            uploads,
        });
    }
    waiting
}

fn upload(
    env: &mut JNIEnv,
    vm: &JavaVM,
    attachments: &GlobalRef,
    uri: &JString,
    images: bool,
) -> Result<Option<Upload>, String> {
    let given = text(env, attachments, "name", uri);
    let mime = text(env, attachments, "type", uri);
    let kind = files::kind(&mime, &given);
    if images && kind == Kind::File {
        return Ok(None);
    }
    let extension = env
        .new_string(&mime)
        .map(|mime| text(env, attachments, "extension", &mime))
        .unwrap_or_default();
    if kind == Kind::File {
        let name = files::name(&given, &mime, &extension, false);
        let file = open(env, attachments, uri).ok_or_else(|| name.clone())?;
        if file.metadata().is_ok_and(|m| m.is_file()) {
            let file = Opened::new(file);
            return Ok(Some(Upload::Open { name, file }));
        }
        let data = read_all_of(file).ok_or_else(|| name.clone())?;
        return Ok(Some(Upload::Bytes {
            name,
            data: data.into(),
        }));
    }
    let whole = match kind {
        Kind::UnreadableImage => None,
        _ => bytes(env, attachments, uri),
    };
    let fits = |data: &Vec<u8>| data.len() as u64 <= MAX_BYTES;
    let jpeg = if whole.as_ref().is_some_and(fits) {
        None
    } else {
        decode(env, vm, attachments, uri).and_then(jpeg_that_fits)
    };
    let name = files::name(&given, &mime, &extension, jpeg.is_some());
    let data = jpeg.or(whole).or_else(|| bytes(env, attachments, uri));
    match data {
        Some(data) => Ok(Some(Upload::Bytes {
            name,
            data: data.into(),
        })),
        None => Err(name),
    }
}

fn text(env: &mut JNIEnv, attachments: &GlobalRef, method: &str, of: &JString) -> String {
    let called = env
        .call_method(
            attachments,
            method,
            "(Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(of)],
        )
        .and_then(|v| v.l());
    settled(env, method, called)
        .map(|text| text_of(env, &JString::from(text)))
        .unwrap_or_default()
}

fn open(env: &mut JNIEnv, attachments: &GlobalRef, uri: &JString) -> Option<File> {
    let called = env
        .call_method(
            attachments,
            "open",
            "(Ljava/lang/String;)I",
            &[JValue::Object(uri)],
        )
        .and_then(|v| v.i());
    let fd = settled(env, "open", called)?;
    Some(unsafe { File::from_raw_fd(fd) })
}

fn read_all_of(mut file: File) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    file.read_to_end(&mut data).ok()?;
    Some(data)
}

fn bytes(env: &mut JNIEnv, attachments: &GlobalRef, uri: &JString) -> Option<Vec<u8>> {
    read_all_of(open(env, attachments, uri)?)
}

struct Photo<'a> {
    vm: &'a JavaVM,
    attachments: &'a GlobalRef,
    bitmap: GlobalRef,
}

fn decode<'a>(
    env: &mut JNIEnv,
    vm: &'a JavaVM,
    attachments: &'a GlobalRef,
    uri: &JString,
) -> Option<Photo<'a>> {
    let called = env
        .call_method(
            attachments,
            "decode",
            "(Ljava/lang/String;)Landroid/graphics/Bitmap;",
            &[JValue::Object(uri)],
        )
        .and_then(|v| v.l());
    let bitmap = settled(env, "decode", called)?;
    Photo::of(env, vm, attachments, &bitmap)
}

impl<'a> Photo<'a> {
    fn of(
        env: &JNIEnv,
        vm: &'a JavaVM,
        attachments: &'a GlobalRef,
        bitmap: &JObject,
    ) -> Option<Photo<'a>> {
        if bitmap.is_null() {
            return None;
        }
        Some(Photo {
            vm,
            attachments,
            bitmap: env.new_global_ref(bitmap).ok()?,
        })
    }
}

impl Picture for Photo<'_> {
    fn jpeg(&self, quality: f64) -> Option<Vec<u8>> {
        let mut env = self.vm.get_env().ok()?;
        let args = [
            JValue::Object(&self.bitmap),
            JValue::Int((quality * 100.0).round() as i32),
        ];
        let called = env
            .call_method(
                self.attachments,
                "jpeg",
                "(Landroid/graphics/Bitmap;I)[B",
                &args,
            )
            .and_then(|v| v.l());
        let jpeg = settled(&mut env, "jpeg", called).filter(|jpeg| !jpeg.is_null())?;
        let jpeg = env.auto_local(JByteArray::from(jpeg));
        env.convert_byte_array(&jpeg).ok()
    }

    fn smaller(&self, scale: f64) -> Option<Self> {
        let mut env = self.vm.get_env().ok()?;
        let args = [JValue::Object(&self.bitmap), JValue::Double(scale)];
        let called = env
            .call_method(
                self.attachments,
                "smaller",
                "(Landroid/graphics/Bitmap;D)Landroid/graphics/Bitmap;",
                &args,
            )
            .and_then(|v| v.l());
        let bitmap = settled(&mut env, "smaller", called)?;
        Photo::of(&env, self.vm, self.attachments, &bitmap)
    }
}
