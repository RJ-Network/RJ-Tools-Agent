// One line per site module. Adding a module = a new folder under sites/ plus one line here; core/ stays untouched.
pub const SITES: &[&str] = &[
    include_str!("sites/generic/manifest.json"),
    include_str!("sites/uji-lokal/manifest.json"),
    include_str!("sites/muse-ai/manifest.json"),
];
