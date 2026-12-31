use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSData, NSError, NSItemProvider, NSString, NSURL};
use objc2_ui_kit::{UIImage, UIPasteboard};

use herdr_frontend::link::{Opened, Upload};
use herdr_frontend_mobile::files;

pub fn paste(address: String, image_only: bool, era: u64) -> Option<String> {
    if !image_only && let Some(text) = super::ui::pasted().filter(|t| !t.is_empty()) {
        return Some(text);
    }
    let board = UIPasteboard::generalPasteboard();
    let providers: Vec<Retained<NSItemProvider>> =
        unsafe { board.itemProviders() }.iter().collect();
    let image = NSString::from_str("public.image");
    let providers = providers
        .into_iter()
        .filter(|p| !image_only || p.hasItemConformingToTypeIdentifier(&image))
        .collect();
    load(address, era, providers);
    None
}

pub fn load(address: String, era: u64, providers: Vec<Retained<NSItemProvider>>) {
    if providers.is_empty() {
        return;
    }
    let batch = Arc::new(Batch {
        address,
        era,
        uploads: Mutex::new(vec![None; providers.len()]),
        left: Mutex::new(providers.len()),
        refused: Mutex::new(None),
    });
    let image = NSString::from_str("public.image");
    for (at, provider) in providers.iter().enumerate() {
        let types: Vec<String> = provider
            .registeredTypeIdentifiers()
            .iter()
            .map(|t| t.to_string())
            .collect();
        let is_image = provider.hasItemConformingToTypeIdentifier(&image);
        let Some(kind) = crate::files::type_to_read(&types, is_image) else {
            batch.done(at, None);
            continue;
        };
        let item = Item {
            suggested: provider.suggestedName().map(|n| n.to_string()),
            image: is_image,
        };
        let batch = batch.clone();
        let handler = RcBlock::new(move |url: *mut NSURL, error: *mut NSError| {
            let (url, error) = unsafe { (url.as_ref(), error.as_ref()) };
            if let Some(error) = error {
                batch.refused(error);
            }
            batch.done(at, url.and_then(|url| from_file(url, &item)));
        });
        let _progress = unsafe {
            provider.loadFileRepresentationForTypeIdentifier_completionHandler(
                &NSString::from_str(kind),
                &handler,
            )
        };
    }
}

struct Item {
    suggested: Option<String>,
    image: bool,
}

struct Batch {
    address: String,
    era: u64,
    uploads: Mutex<Vec<Option<Upload>>>,
    left: Mutex<usize>,
    refused: Mutex<Option<(String, String)>>,
}

impl Batch {
    fn refused(&self, error: &NSError) {
        let unauthorized =
            |e: &NSError| e.domain().to_string() == "PBErrorDomain" && e.code() == 13;
        let why =
            if unauthorized(error) || error.underlyingErrors().iter().any(|e| unauthorized(&e)) {
                (
                    "Pasting from other apps isn't allowed".to_owned(),
                    "Allow it in Settings › Apps › Horde".to_owned(),
                )
            } else {
                (
                    "Couldn't paste".to_owned(),
                    error.localizedDescription().to_string(),
                )
            };
        self.refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert(why);
    }

    fn done(&self, at: usize, upload: Option<Upload>) {
        self.uploads.lock().unwrap_or_else(PoisonError::into_inner)[at] = upload;
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        *left -= 1;
        if *left > 0 {
            return;
        }
        let uploads: Vec<Upload> =
            std::mem::take(&mut *self.uploads.lock().unwrap_or_else(PoisonError::into_inner))
                .into_iter()
                .flatten()
                .collect();
        let refused = self
            .refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let (address, era) = (self.address.clone(), self.era);
        dispatch2::DispatchQueue::main().exec_async(move || {
            super::with_host(move |host| match (uploads.is_empty(), refused) {
                (false, _) => host.send_files(era, &address, uploads),
                (true, Some((title, body))) => host.toast_error(era, &title, &body),
                (true, None) => {}
            });
        });
    }
}

fn from_file(url: &NSURL, item: &Item) -> Option<Upload> {
    from_path(&url.to_file_path()?, item)
}

pub fn send_paths(address: String, era: u64, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("ios-picked".into())
        .spawn(move || {
            let uploads: Vec<Upload> = paths
                .iter()
                .filter_map(|path| {
                    let image = path
                        .extension()
                        .is_some_and(|e| files::image_extension(&e.to_string_lossy()));
                    let upload = from_path(
                        path,
                        &Item {
                            suggested: None,
                            image,
                        },
                    );
                    let _ = std::fs::remove_file(path);
                    upload
                })
                .collect();
            if uploads.is_empty() {
                return;
            }
            dispatch2::DispatchQueue::main().exec_async(move || {
                super::with_host(move |host| host.send_files(era, &address, uploads));
            });
        });
    if let Err(e) = spawned {
        eprintln!("herdr-frontend-ios: can't read the picked files: {e}");
    }
}

fn from_path(path: &Path, item: &Item) -> Option<Upload> {
    let mut file = std::fs::File::open(path).ok()?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let named = |extension| {
        files::file_name(
            item.suggested.as_deref(),
            name.as_deref(),
            &files::nameless(),
            extension,
        )
    };
    if !item.image {
        return Some(Upload::Open {
            name: named(None),
            file: Opened::new(file),
        });
    }
    let mut data = Vec::new();
    file.read_to_end(&mut data).ok()?;
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let too_big = data.len() as u64 > files::MAX_BYTES;
    let jpeg = (!files::readable_image(&extension) || too_big)
        .then(|| jpeg_that_fits(&data))
        .flatten();
    let (data, extension) = match jpeg {
        Some(jpeg) => (jpeg, Some("jpg")),
        None => (data, None),
    };
    Some(Upload::Bytes {
        name: named(extension),
        data: data.into(),
    })
}

struct Photo(Retained<UIImage>);

impl files::Picture for Photo {
    fn jpeg(&self, quality: f64) -> Option<Vec<u8>> {
        Some(self.0.jpeg_representation(quality)?.to_vec())
    }

    fn smaller(&self, scale: f64) -> Option<Photo> {
        let size = unsafe { self.0.size() };
        let smaller = CGSize::new(
            (size.width * scale).floor().max(1.0),
            (size.height * scale).floor().max(1.0),
        );
        self.0.imageByPreparingThumbnailOfSize(smaller).map(Photo)
    }
}

fn jpeg_that_fits(data: &[u8]) -> Option<Vec<u8>> {
    let image = UIImage::imageWithData(&NSData::with_bytes(data))?;
    files::jpeg_that_fits(Photo(image))
}
