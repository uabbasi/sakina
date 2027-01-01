#[macro_export]
macro_rules! symbol {
    ($name:ident, $body:literal) => {
        pub(super) static $name: rune::Icon = rune::Icon {
            name: concat!("sakina-", stringify!($name)),
            view: 24.,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };
    };
}

macro_rules! pub_symbol {
    ($name:ident, $body:literal) => {
        pub static $name: rune::Icon = rune::Icon {
            name: concat!("sakina-", stringify!($name)),
            view: 24.,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };
    };
}

pub use crate::symbol;

pub_symbol!(
    LOTUS,
    r#"<path d="M12 19c-6-5-4-11 0-16 4 5 6 11 0 16Zm-4-8C6 9 4 9 2 9c0 5 3 11 10 11s10-6 10-11c-2 0-4 0-6 2"/>"#
);
pub_symbol!(BOLT, r#"<path d="M13.5 2 4 14h7l-1 8 10-13h-7.5z"/>"#);
pub_symbol!(PULSE, r#"<path d="M2 12h4l3-8 5 16 3-8h5"/>"#);
pub_symbol!(
    COMPASS,
    r#"<circle cx="12" cy="12" r="9.5"/><path d="m17 7-3 7-7 3 3-7zM10 10l4 4"/>"#
);
pub_symbol!(
    BOOK,
    r#"<path d="M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14"/>"#
);
