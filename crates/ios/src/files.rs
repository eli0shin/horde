const NOT_FILES: [&str; 9] = [
    "public.url",
    "public.file-url",
    "public.text",
    "public.plain-text",
    "public.utf8-plain-text",
    "public.utf16-plain-text",
    "com.apple.traditional-mac-plain-text",
    "public.html",
    "public.rtf",
];

const NOT_FILE_PREFIXES: [&str; 4] = [
    "dyn.",
    "com.apple.mobileslideshow.",
    "com.apple.DocumentManager.",
    "com.apple.coredevice.",
];

const READABLE: [&str; 4] = [
    "public.png",
    "public.jpeg",
    "com.compuserve.gif",
    "org.webmproject.webp",
];

const MADE_JPEG: [&str; 4] = [
    "public.heic",
    "public.heif",
    "public.tiff",
    "com.adobe.raw-image",
];

pub fn type_to_read(types: &[String], image: bool) -> Option<&str> {
    let picture = READABLE
        .iter()
        .chain(&MADE_JPEG)
        .find_map(|t| types.iter().find(|have| have == t));
    let file = || {
        types.iter().find(|t| {
            !NOT_FILES.contains(&t.as_str()) && !NOT_FILE_PREFIXES.iter().any(|p| t.starts_with(p))
        })
    };
    if image { picture.or_else(file) } else { file() }.map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn an_image_reads_a_type_agents_read_when_it_has_one() {
        let photo = types(&["public.heic", "public.jpeg"]);
        assert_eq!(type_to_read(&photo, true), Some("public.jpeg"));
        let heic = types(&["public.heic"]);
        assert_eq!(type_to_read(&heic, true), Some("public.heic"));
        assert_eq!(type_to_read(&photo, false), Some("public.heic"));
    }

    #[test]
    fn a_live_photo_reads_its_picture() {
        let live = types(&["com.apple.live-photo-bundle", "public.heic"]);
        assert_eq!(type_to_read(&live, true), Some("public.heic"));
    }

    #[test]
    fn a_video_reads_its_own_type() {
        let recording = types(&["com.apple.quicktime-movie"]);
        assert_eq!(
            type_to_read(&recording, false),
            Some("com.apple.quicktime-movie")
        );
    }

    #[test]
    fn where_it_came_from_and_text_are_not_files() {
        let copied = types(&["public.file-url", "public.url", "com.adobe.pdf"]);
        assert_eq!(type_to_read(&copied, false), Some("com.adobe.pdf"));
        let text = types(&["public.utf8-plain-text", "public.html"]);
        assert_eq!(type_to_read(&text, false), None);
        assert_eq!(type_to_read(&types(&["dyn.ah62d4rv4ge80"]), false), None);
    }

    #[test]
    fn what_photos_and_files_add_to_an_item_is_not_the_file() {
        let photo = types(&[
            "public.jpeg",
            "com.apple.mobileslideshow.asset.localidentifier",
        ]);
        assert_eq!(type_to_read(&photo, true), Some("public.jpeg"));
        let id_first = types(&[
            "com.apple.mobileslideshow.asset.localidentifier",
            "public.heic",
        ]);
        assert_eq!(type_to_read(&id_first, false), Some("public.heic"));
        let copied = types(&[
            "com.apple.DocumentManager.FINode.File",
            "com.apple.macbinary-archive",
        ]);
        assert_eq!(
            type_to_read(&copied, false),
            Some("com.apple.macbinary-archive")
        );
        let synced = types(&["com.apple.coredevice.dtpasteboardd.sync"]);
        assert_eq!(type_to_read(&synced, false), None);
    }
}
