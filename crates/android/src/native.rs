mod settings;

use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use jni::objects::{GlobalRef, JClass, JIntArray, JObject, JObjectArray, JString, JValue};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{JNIEnv, JavaVM};
use ndk::native_window::NativeWindow;
use rune::TouchPhase;

use crate::host::{Effect, Host, Insets, Surface, Target};
use crate::{keys, logcat, networks, send};

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

static VIEW: Mutex<Option<(JavaVM, GlobalRef)>> = Mutex::new(None);
static WAKE_QUEUED: AtomicBool = AtomicBool::new(false);

fn view() -> std::sync::MutexGuard<'static, Option<(JavaVM, GlobalRef)>> {
    VIEW.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn wake_from_any_thread() {
    if WAKE_QUEUED.swap(true, Ordering::AcqRel) {
        return;
    }
    let guard = view();
    let posted = guard.as_ref().is_some_and(|(vm, view)| {
        vm.attach_current_thread_permanently()
            .is_ok_and(|mut env| call(&mut env, view, "postWake", "()V", &[]))
    });
    if !posted {
        WAKE_QUEUED.store(false, Ordering::Release);
    }
}

fn call(env: &mut JNIEnv, view: &JObject, name: &str, sig: &str, args: &[JValue]) -> bool {
    let called = env.call_method(view, name, sig, args);
    settled(env, name, called).is_some()
}

pub fn settled<T>(env: &mut JNIEnv, name: &str, called: jni::errors::Result<T>) -> Option<T> {
    match called {
        Ok(value) => Some(value),
        Err(e) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_describe();
                let _ = env.exception_clear();
            }
            eprintln!("horde: {name}: {e}");
            None
        }
    }
}

fn call_with_text(env: &mut JNIEnv, view: &JObject, name: &str, text: String) {
    let made = env.new_string(text);
    if let Some(text) = settled(env, name, made) {
        let args = [JValue::Object(&text)];
        call(env, view, name, "(Ljava/lang/String;)V", &args);
    }
}

pub fn text_of(env: &mut JNIEnv, text: &JString) -> String {
    if text.is_null() {
        return String::new();
    }
    env.get_string(text).map(String::from).unwrap_or_default()
}

fn with_host<R>(env: &mut JNIEnv, f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    let (result, effects) = HOST.with(|slot| {
        let mut slot = slot.borrow_mut();
        let host = slot.as_mut()?;
        let result = f(host);
        Some((result, host.take_effects()))
    })?;
    perform(env, effects);
    Some(result)
}

fn perform(env: &mut JNIEnv, effects: Vec<Effect>) {
    if effects.is_empty() {
        return;
    }
    let Some(view) = view().as_ref().map(|(_, view)| view.clone()) else {
        return;
    };
    for effect in effects {
        match effect {
            Effect::Frame => {
                call(env, &view, "scheduleFrame", "()V", &[]);
            }
            Effect::WakeAfter(secs) => {
                let ms = (secs * 1000.0).ceil().clamp(1.0, 86_400_000.0) as jlong;
                call(env, &view, "wakeAfter", "(J)V", &[JValue::Long(ms)]);
            }
            Effect::Keyboard(on) => {
                call(
                    env,
                    &view,
                    "showKeyboard",
                    "(Z)V",
                    &[JValue::Bool(on.into())],
                );
            }
            Effect::CloseButton(shown) => {
                let args = [JValue::Bool(shown.into())];
                call(env, &view, "showCloseButton", "(Z)V", &args);
            }
            Effect::Copy(text) => call_with_text(env, &view, "copy", text),
            Effect::OpenSettings(pages) => {
                let pages = serde_json::to_string(&pages).expect("pages always serialize");
                call_with_text(env, &view, "openSettings", pages);
            }
            Effect::SettingsChanged => {
                call(env, &view, "settingsChanged", "()V", &[]);
            }
            Effect::PickFonts => {
                call(env, &view, "pickFonts", "()V", &[]);
            }
            Effect::PasteField => {
                let text = clipboard_text(env, &view);
                with_host(env, |host| host.pasted(None, text));
            }
            Effect::Paste(target) => {
                let text = clipboard_text(env, &view);
                if text.is_empty() {
                    let uris = clipboard_files(env, &view);
                    read(env, &view, target, uris, false);
                } else {
                    with_host(env, |host| host.pasted(Some(&target.address), text));
                }
            }
            Effect::KeepFromBack(rects) => {
                let made = env.new_int_array(rects.len() as i32);
                if let Some(array) = settled(env, "keepFromBack", made) {
                    let filled = env.set_int_array_region(&array, 0, &rects);
                    if settled(env, "keepFromBack", filled).is_some() {
                        call(
                            env,
                            &view,
                            "keepFromBack",
                            "([I)V",
                            &[JValue::Object(&array)],
                        );
                    }
                }
            }
            Effect::PasteImage(target) => {
                let uris = clipboard_files(env, &view);
                read(env, &view, target, uris, true);
            }
            Effect::Share { address, at } => {
                let made = env.new_string(address);
                if let Some(address) = settled(env, "share", made) {
                    let args = [
                        JValue::Object(&address),
                        JValue::Float(at.0),
                        JValue::Float(at.1),
                    ];
                    call(env, &view, "share", "(Ljava/lang/String;FF)V", &args);
                }
            }
            Effect::Open(link) => {
                let opened = env
                    .new_string(&link.url)
                    .and_then(|url| {
                        let args = [JValue::Object(&url)];
                        env.call_method(&view, "openLink", "(Ljava/lang/String;)Z", &args)
                    })
                    .and_then(|v| v.z());
                let opened = settled(env, "openLink", opened) == Some(true);
                with_host(env, |host| host.opened(&link, opened));
            }
            Effect::Keep(ms) => {
                call(env, &view, "keepConnection", "(J)V", &[JValue::Long(ms)]);
            }
            Effect::StopKeeping => {
                call(env, &view, "stopKeeping", "()V", &[]);
            }
        }
    }
}

fn clipboard_text(env: &mut JNIEnv, view: &GlobalRef) -> String {
    let read = env
        .call_method(view, "clipboardText", "()Ljava/lang/String;", &[])
        .and_then(|v| v.l());
    settled(env, "clipboardText", read)
        .map(|text| text_of(env, &JString::from(text)))
        .unwrap_or_default()
}

fn clipboard_files(env: &mut JNIEnv, view: &GlobalRef) -> Vec<String> {
    let read = env
        .call_method(view, "clipboardFiles", "()[Ljava/lang/String;", &[])
        .and_then(|v| v.l());
    settled(env, "clipboardFiles", read)
        .map(|uris| texts_of(env, &JObjectArray::from(uris)))
        .unwrap_or_default()
}

fn texts_of(env: &mut JNIEnv, texts: &JObjectArray) -> Vec<String> {
    let count = env.get_array_length(texts).unwrap_or(0);
    (0..count)
        .filter_map(|i| {
            let text = env.get_object_array_element(texts, i).ok()?;
            let text = env.auto_local(JString::from(text));
            Some(text_of(env, &text))
        })
        .collect()
}

fn read(env: &mut JNIEnv, view: &GlobalRef, target: Target, uris: Vec<String>, images: bool) {
    if uris.is_empty() {
        return;
    }
    let attachments = env
        .call_method(
            view,
            "attachments",
            "()Lcom/eli0shin/horde/Attachments;",
            &[],
        )
        .and_then(|v| v.l())
        .and_then(|attachments| env.new_global_ref(attachments));
    if let Some(attachments) = settled(env, "attachments", attachments)
        && let Ok(vm) = env.get_java_vm()
    {
        send::read(vm, attachments, target, uris, images);
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeCreate(
    mut env: JNIEnv,
    this: JObject,
    folder: JString,
    device_name: JString,
    system: JString,
    since_launch_ms: jlong,
) {
    logcat::install();
    let (Ok(vm), Ok(global)) = (env.get_java_vm(), env.new_global_ref(&this)) else {
        eprintln!("horde: the view has no Java VM");
        return;
    };
    *view() = Some((vm, global));
    if with_host(&mut env, Host::view_replaced).is_some() {
        return;
    }
    let since = Duration::from_millis(since_launch_ms.max(0) as u64);
    let launched = Instant::now()
        .checked_sub(since)
        .unwrap_or_else(Instant::now);
    let folder = text_of(&mut env, &folder);
    let device_name = text_of(&mut env, &device_name);
    let system = text_of(&mut env, &system);
    let host = Host::new(
        Path::new(&folder),
        &device_name,
        &system,
        launched,
        Arc::new(wake_from_any_thread),
    );
    HOST.with(|slot| *slot.borrow_mut() = Some(host));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeSurfaceCreated(
    mut env: JNIEnv,
    _: JObject,
    surface: JObject,
    width: jint,
    height: jint,
    density: jfloat,
    dark: jboolean,
) {
    let window = unsafe { NativeWindow::from_surface(env.get_raw(), surface.as_raw()) };
    let Some(window) = window else {
        eprintln!("horde: the surface has no native window");
        return;
    };
    let surface = Surface {
        window,
        size: (width as f32 / density, height as f32 / density),
        scale: density,
        dark: dark != 0,
    };
    with_host(&mut env, |host| host.attach(surface));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeSurfaceChanged(
    mut env: JNIEnv,
    _: JObject,
    width: jint,
    height: jint,
    density: jfloat,
) {
    let size = (width as f32 / density, height as f32 / density);
    with_host(&mut env, |host| host.resize(size, density));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeSurfaceDestroyed(
    mut env: JNIEnv,
    _: JObject,
) {
    with_host(&mut env, Host::detach);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeFrame(mut env: JNIEnv, _: JObject) {
    with_host(&mut env, Host::frame);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeWake(mut env: JNIEnv, _: JObject) {
    WAKE_QUEUED.store(false, Ordering::Release);
    let read = send::take_read();
    with_host(&mut env, |host| {
        host.read(read);
        host.wake();
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeInsets(
    mut env: JNIEnv,
    _: JObject,
    bars: JIntArray,
    corners: JIntArray,
    keyboard: jint,
    density: jfloat,
) {
    let mut sides = |array: &JIntArray| {
        let mut px = [0; 4];
        let read = env.get_int_array_region(array, 0, &mut px);
        settled(&mut env, "insets", read);
        px.map(|px| px as f32 / density)
    };
    let insets = Insets {
        bars: sides(&bars),
        corners: sides(&corners),
        keyboard: keyboard as f32 / density,
    };
    with_host(&mut env, |host| host.insets(insets));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeBackPressed(
    mut env: JNIEnv,
    _: JObject,
) {
    with_host(&mut env, Host::back_pressed);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeClosePressed(
    mut env: JNIEnv,
    _: JObject,
) {
    with_host(&mut env, Host::close_pressed);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeFlung(
    mut env: JNIEnv,
    _: JObject,
    velocity: jfloat,
) {
    with_host(&mut env, |host| host.flung(velocity));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeSwipedLeft(
    mut env: JNIEnv,
    _: JObject,
    from: jfloat,
    by: jfloat,
) {
    with_host(&mut env, |host| host.swiped_left(from, by));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeConfiguration(
    mut env: JNIEnv,
    _: JObject,
    dark: jboolean,
    hardware_keyboard: jboolean,
    long_press_ms: jint,
) {
    with_host(&mut env, |host| {
        host.long_press(f64::from(long_press_ms) / 1000.0);
        host.dark(dark != 0);
        host.hardware_keyboard(hardware_keyboard != 0);
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeFocus(
    mut env: JNIEnv,
    _: JObject,
    focused: jboolean,
) {
    with_host(&mut env, |host| host.focus(focused != 0));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeTouch(
    mut env: JNIEnv,
    _: JObject,
    phase: jint,
    pointer: jint,
    x: jfloat,
    y: jfloat,
    time_ms: jlong,
    sample_ends: jboolean,
) {
    let phase = match phase {
        0 => TouchPhase::Started,
        1 => TouchPhase::Moved,
        2 => TouchPhase::Ended,
        _ => TouchPhase::Cancelled,
    };
    let time = time_ms as f64 / 1000.0;
    with_host(&mut env, |host| {
        host.touch(pointer as u64, phase, (x, y), time, sample_ends != 0)
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeKey(
    mut env: JNIEnv,
    _: JObject,
    key_code: jint,
    meta: jint,
    typed: jint,
    unmodified: jint,
    down: jboolean,
    repeat: jboolean,
    on_screen: jboolean,
) -> jboolean {
    let raw = keys::raw(key_code, meta, typed, unmodified);
    with_host(&mut env, |host| match on_screen != 0 {
        true => host.typed_key(&raw, down != 0),
        false => host.key(&raw, down != 0, repeat != 0),
    })
    .unwrap_or(false)
    .into()
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeText(
    mut env: JNIEnv,
    _: JObject,
    text: JString,
) {
    let text = text_of(&mut env, &text);
    with_host(&mut env, |host| host.text(&text));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeLeave(
    mut env: JNIEnv,
    _: JObject,
    now_ms: jlong,
) {
    with_host(&mut env, |host| host.leave(now_ms));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeBack(
    mut env: JNIEnv,
    _: JObject,
    now_ms: jlong,
) {
    with_host(&mut env, |host| host.back(now_ms));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeLetGo(mut env: JNIEnv, _: JClass) {
    with_host(&mut env, Host::let_go);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeNetwork(
    mut env: JNIEnv,
    _: JClass,
    usable: jboolean,
    network: jlong,
    beneath: jlong,
) {
    let path = networks::path(usable != 0, network, beneath);
    with_host(&mut env, |host| host.network(path));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativePicked(
    mut env: JNIEnv,
    _: JClass,
    address: JString,
    uris: JObjectArray,
) {
    let address = text_of(&mut env, &address);
    let uris = texts_of(&mut env, &uris);
    let Some(target) = with_host(&mut env, |host| host.picked(address)) else {
        return;
    };
    let Some(view) = view().as_ref().map(|(_, view)| view.clone()) else {
        return;
    };
    read(&mut env, &view, target, uris, false);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_HordeView_nativeFailed(
    mut env: JNIEnv,
    _: JClass,
    title: JString,
    body: JString,
) {
    let title = text_of(&mut env, &title);
    let body = text_of(&mut env, &body);
    with_host(&mut env, |host| host.failed(title, body));
}
