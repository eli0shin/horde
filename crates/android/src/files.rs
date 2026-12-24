use herdr_frontend_mobile::files;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Image,
    UnreadableImage,
}

fn vague(mime: &str) -> bool {
    mime.is_empty() || mime == "application/octet-stream"
}

pub fn kind(mime: &str, name: &str) -> Kind {
    let image = mime.strip_prefix("image/");
    let extension = match image {
        Some(subtype) => subtype,
        None if vague(mime) => name.rsplit_once('.').map_or("", |(_, extension)| extension),
        None => return Kind::File,
    };
    if files::readable_image(extension) {
        Kind::Image
    } else if image.is_some() || files::image_extension(extension) {
        Kind::UnreadableImage
    } else {
        Kind::File
    }
}

pub fn name(given: &str, mime: &str, extension: &str, made_jpeg: bool) -> String {
    let extension = if vague(mime) { "" } else { extension };
    let given = Some(given.trim()).filter(|name| !name.is_empty());
    let from_type = (!extension.is_empty()).then(|| format!("file.{extension}"));
    let new = match (made_jpeg, given) {
        (true, _) => Some("jpg"),
        (false, None) => Some(extension).filter(|e| !e.is_empty()),
        (false, Some(_)) => None,
    };
    let from_type = from_type.as_deref().filter(|_| given.is_some());
    files::file_name(given, from_type, &files::nameless(), new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_images_type_says_whether_agents_read_it_and_its_name_when_the_type_is_vague() {
        for (mime, name, want) in [
            ("image/png", "", Kind::Image),
            ("image/jpeg", "IMG_1.jpg", Kind::Image),
            ("image/webp", "a", Kind::Image),
            ("image/heic", "IMG_1.heic", Kind::UnreadableImage),
            ("image/x-ms-bmp", "a.bmp", Kind::UnreadableImage),
            ("", "a.PNG", Kind::Image),
            ("application/octet-stream", "a.heic", Kind::UnreadableImage),
            ("application/octet-stream", "a.bin", Kind::File),
            ("application/pdf", "a.pdf", Kind::File),
            ("text/plain", "png", Kind::File),
        ] {
            assert_eq!(kind(mime, name), want, "{mime} {name}");
        }
    }

    #[test]
    fn a_name_keeps_its_extension_or_gets_its_types() {
        assert_eq!(
            name("report.pdf", "application/pdf", "pdf", false),
            "report.pdf"
        );
        assert_eq!(
            name("report", "application/pdf", "pdf", false),
            "report.pdf"
        );
        assert_eq!(name("IMG_1.heic", "image/heic", "heic", true), "IMG_1.jpg");
        assert_eq!(name("notes", "", "", false), "notes");
        let pasted = name("", "image/png", "png", false);
        assert!(
            pasted.starts_with("herdr-paste-") && pasted.ends_with(".png"),
            "{pasted}"
        );
        assert!(name(" ", "image/heic", "heic", true).ends_with(".jpg"));
        assert!(!name("", "", "", false).contains('.'));
    }

    #[test]
    fn a_name_with_no_known_extension_isnt_given_the_vague_types() {
        for given in ["Makefile", "LICENSE", ".env", "id_rsa.pub"] {
            assert_eq!(name(given, "application/octet-stream", "bin", false), given);
        }
    }
}
