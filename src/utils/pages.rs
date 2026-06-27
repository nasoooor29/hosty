use std::{collections::HashMap, sync::LazyLock};

use crate::http::models::StatusCode;

pub static DEFAULT_PAGES: LazyLock<HashMap<StatusCode, &'static [u8]>> = LazyLock::new(|| {
    let mut pages = HashMap::new();

    pages.insert(
        StatusCode::BadRequest,
        include_bytes!("../http/pages/400.html").as_slice(),
    );
    pages.insert(
        StatusCode::NotFound,
        include_bytes!("../http/pages/404.html").as_slice(),
    );
    pages.insert(
        StatusCode::MethodNotAllowed,
        include_bytes!("../http/pages/405.html").as_slice(),
    );
    pages.insert(
        StatusCode::PayloadTooLarge,
        include_bytes!("../http/pages/413.html").as_slice(),
    );
    pages.insert(
        StatusCode::InternalServerError,
        include_bytes!("../http/pages/500.html").as_slice(),
    );
    pages.insert(
        StatusCode::VersionNotSupported,
        include_bytes!("../http/pages/505.html").as_slice(),
    );

    pages
});
