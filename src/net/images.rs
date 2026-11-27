//! Retry-aware remote image rendering using GPUI's built-in asset cache.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, EntityId, Global, ImageCacheError, Img, ImgResourceLoader, RenderImage, Resource,
    SharedUri, Window, img,
};

const MAX_RETRIES: u8 = 2;
const RETRY_COOLDOWN: Duration = Duration::from_secs(30);
const MAX_FAILED_IMAGES: usize = 256;

#[derive(Default)]
struct ImageRetries {
    entries: HashMap<SharedUri, RetryEntry>,
    next_ticket: u64,
}

impl Global for ImageRetries {}

struct RetryEntry {
    attempts: u8,
    waiting: bool,
    last_failure: Instant,
    ticket: u64,
    views: HashSet<EntityId>,
}

/// Renders a remote HTTP(S) image using GPUI's asset decoder/cache with bounded retry backoff.
pub fn remote_image(uri: SharedUri) -> Img {
    img(move |window: &mut Window, cx: &mut App| load_remote_image(&uri, window, cx))
}

fn load_remote_image(
    uri: &SharedUri,
    window: &mut Window,
    cx: &mut App,
) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
    let resource = Resource::Uri(uri.clone());
    let result = window.use_asset::<ImgResourceLoader>(&resource, cx);
    if matches!(&result, Some(Ok(_))) {
        if cx.try_global::<ImageRetries>().is_some() {
            cx.global_mut::<ImageRetries>().entries.remove(uri);
        }
    } else if let Some(Err(error)) = &result {
        let retryable = match error {
            ImageCacheError::BadStatus { status, .. } => {
                status.is_server_error() || matches!(status.as_u16(), 408 | 429)
            }
            ImageCacheError::Asset(_) => false,
            _ => true,
        };
        if retryable && schedule_retry(uri, window.current_view(), cx) {
            return None;
        }
    }
    result
}

fn schedule_retry(uri: &SharedUri, view: EntityId, cx: &mut App) -> bool {
    if cx.try_global::<ImageRetries>().is_none() {
        cx.set_global(ImageRetries::default());
    }
    let retries = cx.global_mut::<ImageRetries>();
    if !retries.entries.contains_key(uri) && retries.entries.len() >= MAX_FAILED_IMAGES {
        let oldest = retries
            .entries
            .iter()
            .filter(|(_, entry)| !entry.waiting && entry.last_failure.elapsed() >= RETRY_COOLDOWN)
            .min_by_key(|(_, entry)| entry.last_failure)
            .map(|(uri, _)| uri.clone());
        if let Some(oldest) = oldest {
            retries.entries.remove(&oldest);
        } else {
            return false;
        }
    }

    let entry = retries
        .entries
        .entry(uri.clone())
        .or_insert_with(|| RetryEntry {
            attempts: 0,
            waiting: false,
            last_failure: Instant::now(),
            ticket: 0,
            views: HashSet::new(),
        });

    if entry.waiting {
        entry.views.insert(view);
        return true;
    }
    if entry.attempts >= MAX_RETRIES {
        if entry.last_failure.elapsed() < RETRY_COOLDOWN {
            return false;
        }
        entry.attempts = 0;
    }

    entry.attempts += 1;
    entry.waiting = true;
    entry.last_failure = Instant::now();
    entry.views.insert(view);
    retries.next_ticket += 1;
    entry.ticket = retries.next_ticket;
    let ticket = entry.ticket;
    let delay = Duration::from_millis(500 * u64::from(entry.attempts));
    let uri = uri.clone();
    let timer = cx.background_executor().timer(delay);
    cx.spawn(async move |cx| {
        timer.await;
        cx.update(|cx| {
            if cx.try_global::<ImageRetries>().is_none() {
                return;
            }
            let Some(entry) = cx
                .global_mut::<ImageRetries>()
                .entries
                .get_mut(&uri)
                .filter(|entry| entry.ticket == ticket)
            else {
                return;
            };
            entry.waiting = false;
            let views = std::mem::take(&mut entry.views);
            let resource = Resource::Uri(uri);
            if matches!(cx.fetch_asset::<ImgResourceLoader>(&resource), Some(Err(_))) {
                cx.remove_asset::<ImgResourceLoader>(&resource);
            }
            for view in views {
                cx.notify(view);
            }
        });
    })
    .detach();
    true
}
