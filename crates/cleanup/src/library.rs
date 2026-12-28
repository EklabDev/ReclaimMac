//! The Photos library, only through Apple's PhotoKit. Its files are never touched directly, and
//! macOS itself asks the user to confirm every deletion.

use crate::findings::{Act, Group, Item};
use crate::{image, photos};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSImage;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObjectNSKeyValueCoding, NSSize, NSString};
use objc2_photos::*;
use scanner::Progress;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;

#[derive(serde::Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Granted,
    Denied,
    /// macOS will ask when the library is first opened.
    Ask,
}

fn access_of(s: PHAuthorizationStatus) -> Access {
    match s {
        PHAuthorizationStatus::Authorized | PHAuthorizationStatus::Limited => Access::Granted,
        PHAuthorizationStatus::NotDetermined => Access::Ask,
        _ => Access::Denied,
    }
}

pub fn access() -> Access {
    // SAFETY: a plain query with a valid constant.
    access_of(unsafe { PHPhotoLibrary::authorizationStatusForAccessLevel(PHAccessLevel::ReadWrite) })
}

/// Shows macOS's own permission prompt if it hasn't been answered yet, and waits.
pub fn ask() -> Access {
    let (tx, rx) = std::sync::mpsc::channel();
    let done = RcBlock::new(move |s: PHAuthorizationStatus| {
        let _ = tx.send(access_of(s));
    });
    // SAFETY: the block is copied by the framework and only sends on a channel.
    unsafe { PHPhotoLibrary::requestAuthorizationForAccessLevel_handler(PHAccessLevel::ReadWrite, &done) };
    rx.recv().unwrap_or(Access::Denied)
}

/// A small local picture. Never downloads from iCloud.
fn picture(asset: &PHAsset, px: f64) -> Option<Vec<u8>> {
    let out: Rc<RefCell<Option<Vec<u8>>>> = Rc::default();
    let sink = out.clone();
    let handler = RcBlock::new(move |image: *mut NSImage, _: *mut NSDictionary| {
        // SAFETY: null or a valid image for the duration of the call.
        if let Some(data) = unsafe { image.as_ref() }.and_then(|i| i.TIFFRepresentation()) {
            *sink.borrow_mut() = Some(data.to_vec());
        }
    });
    // SAFETY: synchronous, so the handler runs on this thread before the call returns.
    unsafe {
        let options = PHImageRequestOptions::new();
        options.setSynchronous(true);
        options.setNetworkAccessAllowed(false);
        options.setDeliveryMode(PHImageRequestOptionsDeliveryMode::HighQualityFormat);
        PHImageManager::defaultManager().requestImageForAsset_targetSize_contentMode_options_resultHandler(
            asset, NSSize::new(px, px), PHImageContentMode::AspectFit, Some(&options), &handler);
    }
    out.take()
}

fn file_size(asset: &PHAsset) -> u64 {
    // SAFETY: `fileSize` is undocumented, so an exception is caught and read as unknown.
    unsafe {
        PHAssetResource::assetResourcesForAsset(asset).iter().map(|r| {
            objc2::exception::catch(std::panic::AssertUnwindSafe(|| {
                r.valueForKey(&NSString::from_str("fileSize")).and_then(|v| v.downcast::<NSNumber>().ok()).map_or(0, |n| n.unsignedLongLongValue())
            })).unwrap_or(0)
        }).sum()
    }
}

/// None if cancelled. Call only once access is granted.
pub fn library(progress: &Progress) -> Option<Vec<Group>> {
    let (mut looked, mut shots, mut videos) = (vec![], vec![], vec![]);
    // SAFETY: read-only queries on objects that stay retained while used.
    unsafe {
        let all = PHAsset::fetchAssetsWithOptions(None);
        for n in 0..all.count() {
            if progress.cancel.load(Relaxed) {
                return None;
            }
            objc2::rc::autoreleasepool(|_| {
                let asset = all.objectAtIndex(n);
                let id = asset.localIdentifier().to_string();
                let size = file_size(&asset);
                let subtypes = asset.mediaSubtypes();
                let mut notes = vec![];
                if asset.isFavorite() {
                    notes.push("favourite");
                }
                if subtypes.contains(PHAssetMediaSubtype::PhotoLive) {
                    notes.push("Live Photo");
                }
                if asset.hasAdjustments() {
                    notes.push("edited");
                }
                let item = |key: &str| Item {
                    key: format!("{key}:{id}"), id: None, path: String::new(),
                    label: Some(asset.creationDate().map_or("Photo".into(), |d| date(d.timeIntervalSince1970() as i64))),
                    size, age_days: None, note: (!notes.is_empty()).then(|| notes.join(", ")), blocked: None, set: None, on: false, act: Act::Photo(id.clone()),
                };
                progress.files.fetch_add(1, Relaxed);
                progress.bytes.fetch_add(size, Relaxed);
                match asset.mediaType() {
                    PHAssetMediaType::Video if size >= 100_000_000 => videos.push(item("libvideos")),
                    PHAssetMediaType::Image if subtypes.contains(PHAssetMediaSubtype::PhotoScreenshot) => shots.push(item("libshots")),
                    PHAssetMediaType::Image => {
                        if let Some(mut look) = picture(&asset, 256.0).and_then(|p| image::look_data(&p)) {
                            (look.width, look.height) = (asset.pixelWidth() as u32, asset.pixelHeight() as u32);
                            looked.push((item("libsimilar"), look));
                        }
                    }
                    _ => {}
                }
            });
        }
    }
    let method = "Move to Recently Deleted";
    for l in [&mut shots, &mut videos] {
        l.sort_by_key(|i: &Item| std::cmp::Reverse(i.size));
    }
    let mut groups = vec![
        photos::group("libsimilar", "Similar photos in Photos", "Close matches, side by side", method, photos::similar(looked)),
        photos::group("libshots", "Screenshots in Photos", "Pictures of your screen", method, shots),
        photos::group("libvideos", "Large videos in Photos", "Over 100 MB", method, videos),
    ];
    groups.retain(|g| !g.items.is_empty());
    Some(groups)
}

fn find(ids: &[String]) -> Retained<PHFetchResult<PHAsset>> {
    let ids: Vec<_> = ids.iter().map(|i| NSString::from_str(i)).collect();
    // SAFETY: a query with a valid array of strings.
    unsafe { PHAsset::fetchAssetsWithLocalIdentifiers_options(&NSArray::from_retained_slice(&ids), None) }
}

pub fn thumbnail(id: &str, px: i32) -> Option<Vec<u8>> {
    // SAFETY: `firstObject` returns a retained asset or nil.
    let asset = unsafe { find(&[id.into()]).firstObject() }?;
    image::thumbnail_data(&picture(&asset, px as f64)?, px)
}

/// macOS shows its own confirmation. Deleted items stay in Recently Deleted for up to 30 days.
pub fn delete(ids: &[String]) -> Result<(), String> {
    if access() != Access::Granted {
        return Err("ReclaimMac doesn't have access to Photos".into());
    }
    let assets = find(ids);
    // SAFETY: the change request is made inside a change block, as PhotoKit requires.
    unsafe {
        let change = RcBlock::new(move || {
            let assets: &AnyObject = &assets;
            let _: () = objc2::msg_send![objc2::class!(PHAssetChangeRequest), deleteAssets: assets];
        });
        PHPhotoLibrary::sharedPhotoLibrary().performChangesAndWait_error(RcBlock::as_ptr(&change)).map_err(|e| {
            // 3072: the user chose not to delete.
            if e.code() == 3072 { "You chose not to delete these".into() } else { e.localizedDescription().to_string() }
        })
    }
}

/// "2026-03-14", without pulling in a calendar library.
fn date(t: i64) -> String {
    let z = t.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{}-{m:02}-{:02}", yoe + era * 400 + (m <= 2) as i64, doy - (153 * mp + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date(0), "1970-01-01");
        assert_eq!(super::date(951_782_400), "2000-02-29");
        assert_eq!(super::date(1_798_416_000), "2026-12-28");
    }
}
