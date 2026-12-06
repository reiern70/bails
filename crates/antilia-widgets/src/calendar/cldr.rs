// The weeks and clocks of the regions, and the likely region of each language of two letters, for the calendars of the
// widgets (#229), without ICU: derived from the Unicode CLDR, version 48 (the JSON of tag 48.0.0 of
// github.com/unicode-org/cldr-json), its files cldr-core/supplemental/weekData.json (`firstDay`; Monday, the world's,
// for the regions that are in none of the lists below), timeData.json (`_preferred`: `h` is a clock of 12 hours, `H`,
// the world's, of 24) and likelySubtags.json (the languages of two letters alone). Only regions of two letters are
// kept. The data are the Unicode Consortium's, under the Unicode License v3, whose notice follows, as it asks.
//
// UNICODE LICENSE V3
//
// COPYRIGHT AND PERMISSION NOTICE
//
// Copyright © 2015-2024 Unicode, Inc.
//
// NOTICE TO USER: Carefully read the following legal agreement. BY
// DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
// SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
// TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
// DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.
//
// Permission is hereby granted, free of charge, to any person obtaining a
// copy of data files and any associated documentation (the "Data Files") or
// software and any associated documentation (the "Software") to deal in the
// Data Files or Software without restriction, including without limitation
// the rights to use, copy, modify, merge, publish, distribute, and/or sell
// copies of the Data Files or Software, and to permit persons to whom the
// Data Files or Software are furnished to do so, provided that either (a)
// this copyright and permission notice appear with all copies of the Data
// Files or Software, or (b) this copyright and permission notice appear in
// associated Documentation.
//
// THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
// KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
// THIRD PARTY RIGHTS.
//
// IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
// BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
// OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
// WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
// ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
// FILES OR SOFTWARE.
//
// Except as contained in this notice, the name of a copyright holder shall
// not be used in advertising or otherwise to promote the sale, use or other
// dealings in these Data Files or Software without prior written
// authorization of the copyright holder.
//
// SPDX-License-Identifier: Unicode-3.0

/// The regions whose weeks start on Sunday (`firstDay` `sun`), sorted.
pub(super) const SUNDAY_FIRST: [&str; 56] = [
    "AG", "AS", "BD", "BR", "BS", "BT", "BW", "BZ", "CA", "CO", "DM", "DO", "ET", "GT", "GU", "HK", "HN", "ID", "IL",
    "IN", "IS", "JM", "JP", "KE", "KH", "KR", "LA", "MH", "MM", "MO", "MT", "MX", "MZ", "NI", "NP", "PA", "PE", "PH",
    "PK", "PR", "PT", "PY", "SA", "SG", "SV", "TH", "TT", "TW", "UM", "US", "VE", "VI", "WS", "YE", "ZA", "ZW",
];

/// The regions whose weeks start on Saturday (`firstDay` `sat`), sorted.
pub(super) const SATURDAY_FIRST: [&str; 14] = [
    "AF", "BH", "DJ", "DZ", "EG", "IQ", "IR", "JO", "KW", "LY", "OM", "QA", "SD", "SY",
];

/// The regions whose weeks start on Friday (`firstDay` `fri`), sorted.
pub(super) const FRIDAY_FIRST: [&str; 1] = ["MV"];

/// The regions whose clocks have 12 hours (`_preferred` `h`), sorted.
pub(super) const TWELVE_HOURS: [&str; 104] = [
    "AE", "AG", "AL", "AR", "AS", "AU", "BB", "BD", "BH", "BM", "BN", "BO", "BS", "BT", "CA", "CL", "CO", "CR", "CU",
    "CY", "DJ", "DM", "DO", "DZ", "EC", "EG", "EH", "ER", "ET", "FJ", "FM", "GD", "GH", "GM", "GR", "GT", "GU", "GY",
    "HK", "HN", "IN", "IQ", "JM", "JO", "KH", "KI", "KN", "KP", "KR", "KW", "KY", "LB", "LC", "LR", "LS", "LY", "MH",
    "MO", "MP", "MR", "MW", "MX", "MY", "NA", "NI", "NZ", "OM", "PA", "PE", "PG", "PH", "PK", "PR", "PS", "PW", "PY",
    "QA", "SA", "SB", "SD", "SG", "SL", "SO", "SS", "SV", "SY", "SZ", "TC", "TD", "TN", "TO", "TT", "TW", "UM", "US",
    "UY", "VC", "VE", "VG", "VI", "VU", "WS", "YE", "ZM",
];

/// The likely region of each language of two letters, sorted by the language.
pub(super) const LIKELY_REGIONS: [(&str, &str); 183] = [
    ("aa", "ET"),
    ("ab", "GE"),
    ("ae", "IR"),
    ("af", "ZA"),
    ("ak", "GH"),
    ("am", "ET"),
    ("an", "ES"),
    ("ar", "EG"),
    ("as", "IN"),
    ("av", "RU"),
    ("ay", "BO"),
    ("az", "AZ"),
    ("ba", "RU"),
    ("be", "BY"),
    ("bg", "BG"),
    ("bi", "VU"),
    ("bm", "ML"),
    ("bn", "BD"),
    ("bo", "CN"),
    ("br", "FR"),
    ("bs", "BA"),
    ("ca", "ES"),
    ("ce", "RU"),
    ("ch", "GU"),
    ("co", "FR"),
    ("cr", "CA"),
    ("cs", "CZ"),
    ("cu", "RU"),
    ("cv", "RU"),
    ("cy", "GB"),
    ("da", "DK"),
    ("de", "DE"),
    ("dv", "MV"),
    ("dz", "BT"),
    ("ee", "GH"),
    ("el", "GR"),
    ("en", "US"),
    ("es", "ES"),
    ("et", "EE"),
    ("eu", "ES"),
    ("fa", "IR"),
    ("ff", "SN"),
    ("fi", "FI"),
    ("fj", "FJ"),
    ("fo", "FO"),
    ("fr", "FR"),
    ("fy", "NL"),
    ("ga", "IE"),
    ("gd", "GB"),
    ("gl", "ES"),
    ("gn", "PY"),
    ("gu", "IN"),
    ("gv", "IM"),
    ("ha", "NG"),
    ("he", "IL"),
    ("hi", "IN"),
    ("ho", "PG"),
    ("hr", "HR"),
    ("ht", "HT"),
    ("hu", "HU"),
    ("hy", "AM"),
    ("hz", "NA"),
    ("id", "ID"),
    ("ie", "EE"),
    ("ig", "NG"),
    ("ii", "CN"),
    ("ik", "US"),
    ("in", "ID"),
    ("is", "IS"),
    ("it", "IT"),
    ("iu", "CA"),
    ("iw", "IL"),
    ("ja", "JP"),
    ("ji", "UA"),
    ("jv", "ID"),
    ("jw", "ID"),
    ("ka", "GE"),
    ("kg", "CD"),
    ("ki", "KE"),
    ("kj", "NA"),
    ("kk", "KZ"),
    ("kl", "GL"),
    ("km", "KH"),
    ("kn", "IN"),
    ("ko", "KR"),
    ("kr", "NG"),
    ("ks", "IN"),
    ("ku", "TR"),
    ("kv", "RU"),
    ("kw", "GB"),
    ("ky", "KG"),
    ("la", "VA"),
    ("lb", "LU"),
    ("lg", "UG"),
    ("li", "NL"),
    ("ln", "CD"),
    ("lo", "LA"),
    ("lt", "LT"),
    ("lu", "CD"),
    ("lv", "LV"),
    ("mg", "MG"),
    ("mh", "MH"),
    ("mi", "NZ"),
    ("mk", "MK"),
    ("ml", "IN"),
    ("mn", "MN"),
    ("mo", "RO"),
    ("mr", "IN"),
    ("ms", "MY"),
    ("mt", "MT"),
    ("my", "MM"),
    ("na", "NR"),
    ("nb", "NO"),
    ("nd", "ZW"),
    ("ne", "NP"),
    ("ng", "NA"),
    ("nl", "NL"),
    ("nn", "NO"),
    ("no", "NO"),
    ("nr", "ZA"),
    ("nv", "US"),
    ("ny", "MW"),
    ("oc", "FR"),
    ("oj", "CA"),
    ("om", "ET"),
    ("or", "IN"),
    ("os", "GE"),
    ("pa", "IN"),
    ("pi", "GB"),
    ("pl", "PL"),
    ("ps", "AF"),
    ("pt", "BR"),
    ("qu", "PE"),
    ("rm", "CH"),
    ("rn", "BI"),
    ("ro", "RO"),
    ("ru", "RU"),
    ("rw", "RW"),
    ("sa", "IN"),
    ("sc", "IT"),
    ("sd", "PK"),
    ("se", "NO"),
    ("sg", "CF"),
    ("si", "LK"),
    ("sk", "SK"),
    ("sl", "SI"),
    ("sm", "WS"),
    ("sn", "ZW"),
    ("so", "SO"),
    ("sq", "AL"),
    ("sr", "RS"),
    ("ss", "ZA"),
    ("st", "ZA"),
    ("su", "ID"),
    ("sv", "SE"),
    ("sw", "TZ"),
    ("ta", "IN"),
    ("te", "IN"),
    ("tg", "TJ"),
    ("th", "TH"),
    ("ti", "ET"),
    ("tk", "TM"),
    ("tl", "PH"),
    ("tn", "ZA"),
    ("to", "TO"),
    ("tr", "TR"),
    ("ts", "ZA"),
    ("tt", "RU"),
    ("ty", "PF"),
    ("ug", "CN"),
    ("uk", "UA"),
    ("ur", "PK"),
    ("uz", "UZ"),
    ("ve", "ZA"),
    ("vi", "VN"),
    ("wa", "BE"),
    ("wo", "SN"),
    ("xh", "ZA"),
    ("yi", "UA"),
    ("yo", "NG"),
    ("za", "CN"),
    ("zh", "CN"),
    ("zu", "ZA"),
];
