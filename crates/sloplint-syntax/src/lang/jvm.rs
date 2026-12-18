const DOMAIN_TLDS: &[&str] = &[
    "com", "org", "net", "io", "dev", "edu", "gov", "mil", "co", "me", "ai", "biz", "info", "uk",
    "de", "fr", "nl", "ch", "se", "no", "fi", "dk", "pl", "cz", "sk", "at", "be", "it", "es", "pt",
    "ie", "hu", "ro", "gr", "lt", "lv", "ee", "si", "is", "lu", "ua", "tr", "ru", "cn", "jp", "kr",
    "tw", "hk", "sg", "au", "nz", "ca", "us", "eu", "br", "mx", "ar", "cl", "za", "il",
];

pub(super) fn package_root(package: &str) -> Option<&str> {
    let mut parts = package.split('.');
    let head = parts.next()?;
    let first = head.trim_end();
    if matches!(first, "" | "java" | "javax" | "jdk" | "sun") {
        return None;
    }
    if !DOMAIN_TLDS.contains(&first) {
        return Some(first);
    }
    let Some(second) = parts.next() else {
        return Some(first);
    };
    let root = package[..head.len() + 1 + second.len()].trim_end();
    match (root, parts.next()) {
        ("org.w3c", Some("dom")) | ("org.xml", Some("sax")) | ("org.ietf", Some("jgss")) => None,
        ("com.sun", Some("source" | "jdi" | "management")) => None,
        ("com.sun", Some("tools"))
            if matches!(parts.next(), Some("javac" | "attach" | "jconsole")) =>
        {
            None
        }
        ("com.sun", Some("net")) if parts.next() == Some("httpserver") => None,
        ("com.sun", Some("nio")) if matches!(parts.next(), Some("sctp" | "file")) => None,
        ("com.sun", Some("security")) if matches!(parts.next(), Some("auth" | "jgss")) => None,
        _ => Some(root),
    }
}
