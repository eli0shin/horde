use std::path::PathBuf;

use herdr_frontend_mobile::settings::{Act, Page};
use jni::JNIEnv;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jdouble};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{settled, text_of, with_host};

fn read<T: DeserializeOwned>(env: &mut JNIEnv, json: &JString) -> Option<T> {
    let text = text_of(env, json);
    serde_json::from_str(&text)
        .inspect_err(|e| eprintln!("horde: the settings screens sent {text:?}: {e}"))
        .ok()
}

fn java_text<'a>(env: &mut JNIEnv<'a>, text: Option<String>) -> JString<'a> {
    text.and_then(|text| {
        let made = env.new_string(text);
        settled(env, "settings", made)
    })
    .unwrap_or_else(|| JString::from(JObject::null()))
}

fn java_json<'a>(env: &mut JNIEnv<'a>, value: Option<impl Serialize>) -> JString<'a> {
    let text = value.and_then(|v| serde_json::to_string(&v).ok());
    java_text(env, text)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_SettingsScreens_nativeScreen<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    page: JString<'a>,
) -> JString<'a> {
    let screen = read::<Page>(&mut env, &page)
        .and_then(|page| with_host(&mut env, |host| host.settings_screen(&page)).flatten());
    java_json(&mut env, screen)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_SettingsScreens_nativeAct<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    act: JString<'a>,
) -> JString<'a> {
    let next = read::<Act>(&mut env, &act)
        .and_then(|act| with_host(&mut env, |host| host.settings_act(&act)));
    java_json(&mut env, next)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_SettingsScreens_nativeSave<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    page: JString<'a>,
    fields: JString<'a>,
) -> JString<'a> {
    let page = read::<Page>(&mut env, &page);
    let fields = read::<Vec<String>>(&mut env, &fields);
    let refused = match page.zip(fields) {
        Some((page, fields)) => {
            with_host(&mut env, |host| host.save_machine(&page, &fields).err()).flatten()
        }
        None => Some("The app couldn't read the form.".into()),
    };
    java_text(&mut env, refused)
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_SettingsScreens_nativeFontSize(
    mut env: JNIEnv,
    _: JClass,
    size: jdouble,
) {
    with_host(&mut env, |host| host.font_size(size as f32));
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_eli0shin_horde_SettingsScreens_nativeImportFonts(
    mut env: JNIEnv,
    _: JClass,
    paths: JString,
) -> jboolean {
    read::<Vec<PathBuf>>(&mut env, &paths)
        .and_then(|paths| with_host(&mut env, |host| host.import_fonts(&paths)))
        .unwrap_or(false)
        .into()
}
