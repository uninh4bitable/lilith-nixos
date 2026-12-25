.pragma library

// Reads the theme's settings: SDDM's config object (stringValue), or a plain map (the tests and
// the preview harness). Every reader checks the value and keeps the default when it is missing
// or malformed, so a broken export never breaks the login.

function raw(cfg, key) {
    if (!cfg)
        return ""
    const v = typeof cfg.stringValue === "function" ? cfg.stringValue(key) : cfg[key]
    return v === undefined || v === null ? "" : String(v).trim()
}

function colour(cfg, key, fallback) {
    const v = raw(cfg, key)
    // Only #rrggbb goes on: QML reads an 8-digit colour as #aarrggbb, the export writes #rrggbbaa.
    return /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(v) ? v.slice(0, 7).toLowerCase() : fallback
}

function integer(cfg, key, fallback, lo, hi) {
    const v = raw(cfg, key)
    const n = /^-?[0-9]+$/.test(v) ? parseInt(v, 10) : parseInt(fallback, 10)
    return Math.max(lo, Math.min(hi, n))
}

function real(cfg, key, fallback, lo, hi) {
    const v = raw(cfg, key)
    const n = /^-?([0-9]+\.?[0-9]*|\.[0-9]+)$/.test(v) ? parseFloat(v) : parseFloat(fallback)
    return Math.max(lo, Math.min(hi, n))
}

function flag(cfg, key, fallback) {
    const v = raw(cfg, key).toLowerCase()
    if (v === "true" || v === "1")
        return true
    if (v === "false" || v === "0")
        return false
    return fallback === "true"
}

function word(cfg, key, fallback) {
    const v = raw(cfg, key)
    return /^[a-z0-9-]{1,32}$/.test(v) ? v : fallback
}
