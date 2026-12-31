/// What an image is made to fit. Agents scale a bigger one down anyway.
pub const MAX_BYTES: u64 = 8 << 20;

const READABLE: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

pub fn image_extension(extension: &str) -> bool {
    const OTHERS: [&str; 5] = ["heic", "heif", "tif", "tiff", "bmp"];
    let extension = extension.to_ascii_lowercase();
    readable_image(&extension) || OTHERS.contains(&extension.as_str())
}

pub fn readable_image(extension: &str) -> bool {
    READABLE.contains(&extension.to_ascii_lowercase().as_str())
}

pub fn file_name(
    suggested: Option<&str>,
    file: Option<&str>,
    fallback: &str,
    extension: Option<&str>,
) -> String {
    let clean = |s: &str| {
        let s = s.trim().replace(['/', '\0'], "_");
        (!s.is_empty() && s != "." && s != "..").then_some(s)
    };
    let split = |n: &str| {
        n.rsplit_once('.')
            .filter(|(stem, ext)| !stem.is_empty() && !ext.is_empty())
            .map(|(stem, ext)| (stem.to_owned(), ext.to_owned()))
    };
    let file = file.and_then(clean);
    let name = suggested
        .and_then(clean)
        .or_else(|| file.clone())
        .unwrap_or_else(|| fallback.to_owned());
    match extension {
        Some(new) => {
            let stem = split(&name).map_or_else(|| name.clone(), |(stem, _)| stem);
            format!("{stem}.{new}")
        }
        None if split(&name).is_none() => match file.as_deref().and_then(split) {
            Some((_, ext)) => format!("{name}.{ext}"),
            None => name,
        },
        None => name,
    }
}

const QUALITIES: [f64; 3] = [0.9, 0.75, 0.6];

fn shrink(bytes: u64) -> f64 {
    (MAX_BYTES as f64 / bytes as f64).sqrt().min(1.0) * 0.9
}

pub trait Picture: Sized {
    fn jpeg(&self, quality: f64) -> Option<Vec<u8>>;
    fn smaller(&self, scale: f64) -> Option<Self>;
}

pub fn jpeg_that_fits(mut picture: impl Picture) -> Option<Vec<u8>> {
    let mut jpeg = Vec::new();
    for pass in 0..20 {
        let qualities = if pass == 0 {
            &QUALITIES[..]
        } else {
            &QUALITIES[QUALITIES.len() - 1..]
        };
        for &quality in qualities {
            jpeg = picture.jpeg(quality)?;
            if jpeg.len() as u64 <= MAX_BYTES {
                return Some(jpeg);
            }
        }
        picture = picture.smaller(shrink(jpeg.len() as u64))?;
    }
    Some(jpeg)
}

pub fn nameless() -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("herdr-paste-{stamp}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_files_extension_says_whether_its_an_image() {
        for image in ["png", "JPG", "jpeg", "heic", "HEIF", "tiff", "webp"] {
            assert!(image_extension(image), "{image}");
        }
        for not in ["pdf", "md", "mov", ""] {
            assert!(!image_extension(not), "{not}");
        }
    }

    #[test]
    fn heic_and_tiff_are_made_jpeg() {
        for ok in ["png", "jpg", "JPEG", "gif", "webp"] {
            assert!(readable_image(ok), "{ok}");
        }
        for no in ["heic", "heif", "tiff", "bmp"] {
            assert!(!readable_image(no), "{no}");
        }
    }

    #[test]
    fn a_name_keeps_its_extension_or_gets_its_types() {
        assert_eq!(
            file_name(Some("report.pdf"), Some("tmp-1.pdf"), "x", None),
            "report.pdf"
        );
        assert_eq!(
            file_name(Some("IMG_0042"), Some("IMG_0042.heic"), "x", None),
            "IMG_0042.heic"
        );
        assert_eq!(
            file_name(Some("IMG_0042"), Some("IMG_0042.heic"), "x", Some("jpg")),
            "IMG_0042.jpg"
        );
        assert_eq!(
            file_name(None, Some("IMG_0042.HEIC"), "x", Some("jpg")),
            "IMG_0042.jpg"
        );
        assert_eq!(
            file_name(None, None, "herdr-paste-1", Some("png")),
            "herdr-paste-1.png"
        );
        assert_eq!(file_name(Some("a/b"), Some("t.txt"), "x", None), "a_b.txt");
        assert_eq!(file_name(Some(".."), None, "x", None), "x");
    }

    #[test]
    fn a_too_big_image_shrinks_by_the_root_of_the_overshoot() {
        let at = shrink(MAX_BYTES * 4);
        assert!((at - 0.45).abs() < 1e-9, "{at}");
        let just_over = shrink(MAX_BYTES + 1);
        assert!(
            just_over > 0.89 && just_over <= 0.9,
            "always some smaller: {just_over}"
        );
    }

    struct Drawn<'a> {
        bytes: f64,
        tried: &'a std::cell::RefCell<Vec<(f64, f64)>>,
    }

    impl Picture for Drawn<'_> {
        fn jpeg(&self, quality: f64) -> Option<Vec<u8>> {
            self.tried.borrow_mut().push((self.bytes, quality));
            Some(vec![0; (self.bytes * quality) as usize])
        }

        fn smaller(&self, scale: f64) -> Option<Self> {
            Some(Drawn {
                bytes: self.bytes * scale * scale,
                tried: self.tried,
            })
        }
    }

    #[test]
    fn a_jpeg_loses_quality_before_size_until_it_fits() {
        let fits = |bytes: f64| {
            let tried = std::cell::RefCell::new(Vec::new());
            let jpeg = jpeg_that_fits(Drawn {
                bytes,
                tried: &tried,
            })
            .unwrap();
            assert!(jpeg.len() as u64 <= MAX_BYTES);
            tried.into_inner()
        };
        let max = MAX_BYTES as f64;
        assert_eq!(fits(max), [(max, 0.9)]);
        assert_eq!(fits(max * 1.2), [(max * 1.2, 0.9), (max * 1.2, 0.75)]);
        let tried = fits(max * 4.0);
        assert_eq!(tried.len(), 4);
        assert!(tried[3].0 < max * 4.0 && tried[3].1 == 0.6, "{tried:?}");
    }
}
