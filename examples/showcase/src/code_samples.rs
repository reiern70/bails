//! The code editor page's samples: a file in each language it shows.

use std::borrow::Cow;

use antilia_widgets::CodeLanguage;

/// A sample: the key of its language, the name of its file, its grammar and its text.
pub struct Sample {
    /// The key of its language, in the drop-down and in the session.
    pub key: &'static str,
    /// The name of its file.
    pub name: &'static str,
    /// The grammar the editor highlights it by.
    pub language: CodeLanguage,
    /// Its text, as the page starts it.
    pub text: &'static str,
}

/// The samples, in the order of the drop-down.
pub static SAMPLES: [Sample; 6] = [
    Sample {
        key: "java",
        name: "Order.java",
        language: CodeLanguage::Java,
        text: JAVA,
    },
    Sample {
        key: "javascript",
        name: "words.js",
        language: CodeLanguage::JavaScript,
        text: JAVASCRIPT,
    },
    Sample {
        key: "typescript",
        name: "readings.ts",
        language: CodeLanguage::TypeScript,
        text: TYPESCRIPT,
    },
    Sample {
        key: "json",
        name: "package.json",
        language: CodeLanguage::Json,
        text: JSON,
    },
    Sample {
        key: "markdown",
        name: "README.md",
        language: CodeLanguage::Markdown,
        text: MARKDOWN,
    },
    Sample {
        key: "log",
        name: "shop.log",
        language: CodeLanguage::Page(Cow::Borrowed("log")),
        text: LOG,
    },
];

impl Sample {
    /// The sample of the language `key`, the first one when there is none.
    pub fn of(key: &str) -> &'static Sample {
        SAMPLES.iter().find(|sample| sample.key == key).unwrap_or(&SAMPLES[0])
    }
}

const JAVA: &str = r#"package com.example.shop;

import java.math.BigDecimal;
import java.util.List;

/**
 * An order: its lines, and what they come to.
 */
public record Order(String customer, List<Line> lines)
{
    public record Line(String product, int quantity, BigDecimal price)
    {
        BigDecimal total()
        {
            return price.multiply(BigDecimal.valueOf(quantity));
        }
    }

    public BigDecimal total()
    {
        return lines.stream()
            .map(Line::total)
            .reduce(BigDecimal.ZERO, BigDecimal::add);
    }

    public boolean isEmpty()
    {
        return lines.isEmpty(); // nothing ordered yet
    }
}
"#;

const JAVASCRIPT: &str = r#"// Counts the words of a text, the most frequent first.
export function countWords(text, top = 5) {
    const counts = new Map();
    for (const word of text.toLowerCase().match(/\p{L}+/gu) ?? []) {
        counts.set(word, (counts.get(word) ?? 0) + 1);
    }
    return [...counts]
        .sort(([, a], [, b]) => b - a)
        .slice(0, top)
        .map(([word, count]) => `${word}: ${count}`);
}

console.log(countWords('the cat and the hat and the bat'));
"#;

const TYPESCRIPT: &str = r#"/** A temperature, in the unit it was measured in. */
interface Reading {
    value: number;
    unit: 'C' | 'F';
    at: Date;
}

export function toCelsius(reading: Reading): number {
    return reading.unit === 'C' ? reading.value : (reading.value - 32) * 5 / 9;
}

export function average(readings: readonly Reading[]): number | null {
    if (!readings.length) {
        return null;
    }
    const sum = readings.reduce((total, each) => total + toCelsius(each), 0);
    return Math.round(sum / readings.length * 10) / 10;
}
"#;

const JSON: &str = r#"{
    "name": "shop-front",
    "version": "1.4.0",
    "private": true,
    "scripts": {
        "build": "vite build",
        "test": "vitest run"
    },
    "dependencies": {
        "@antilia/react": "^1.0.0",
        "react": "^19.0.0"
    },
    "browserslist": ["defaults", "not dead"],
    "sideEffects": false
}
"#;

const MARKDOWN: &str = r#"# Shop front

A **small** shop, built with *Bails Widgets*.

## Getting started

1. Install the dependencies: `npm install`
2. Run it: `npm run dev`
3. Open [the shop](http://localhost:5173)

## An order in Java

```java
Order order = new Order("Ada", List.of(new Line("tea", 2, price)));
BigDecimal total = order.total();
```

## Its settings

```json
{ "currency": "EUR", "taxes": true }
```

> Fenced code blocks take the grammar of their language.
"#;

const LOG: &str = r#"2026-10-14 08:12:03.114 INFO  [main] Starting the shop on port 8080
2026-10-14 08:12:04.502 INFO  [main] Connected to "jdbc:postgresql://db/shop"
2026-10-14 08:13:17.020 WARN  [http-3] Slow request: GET /orders took 1840 ms
2026-10-14 08:14:45.866 ERROR [http-7] Order 4711 failed: IllegalStateException
2026-10-14 08:14:45.867 DEBUG [http-7] Rolled back the transaction
2026-10-14 08:15:00.000 INFO  [scheduler] Sent 12 confirmation emails
"#;

/// The files the third case opens in tabs: the keys of their samples.
pub const FILES: [&str; 4] = ["java", "javascript", "json", "markdown"];

/// The name of the notes in Markdown the second case shows beside their preview.
pub const NOTES_NAME: &str = "NOTES.md";

/// The notes in Markdown, as the page starts them.
pub const NOTES: &str = r#"# Release notes

The **shop** now shows *what you type* as you type it: edit on the left, read on the
right, and find [the other demos](./) in a new tab.

## What changed

- [x] A code editor, in any language
- [x] Markdown with a ~~separate~~ live preview
- [ ] Coffee, still to do

| Widget | Light | Dark | Phone |
|:--|:-:|:-:|:-:|
| Code editor | ✓ | ✓ | ✓ |
| Preview | ✓ | ✓ | ✓ |

## The total of an order

```java
BigDecimal total = order.lines().stream()
    .map(Line::total)
    .reduce(BigDecimal.ZERO, BigDecimal::add);
```

> HTML such as <b>this</b> shows as text: the preview never runs what it shows.

---

1. Edit on the left
2. Read on the right
3. Save with `Ctrl+S`

## Keeping the preview in step

Tick *Keep the preview in step* and the preview follows the place you are at: move the
cursor, type or scroll the editor, and the part of the preview it matches comes into view.
Untick it, and each side scrolls on its own.

### In a long text

The longer the notes, the more it helps: on its own, the preview often shows another part
than the one being edited; in step, the heading you write under stays in sight beside you.
"#;

/// The name of the settings in JSON the fourth case checks as the user leaves them.
pub const SETTINGS_NAME: &str = "settings.json";

/// The settings in JSON, as the page starts them.
pub const SETTINGS: &str = r#"{
    "theme": "ocean",
    "editor": {
        "tabSize": 4,
        "lineWrapping": false,
        "languages": ["java", "json", "markdown"]
    },
    "autosave": true,
    "recent": [
        { "file": "Order.java", "line": 12 },
        { "file": "package.json", "line": 3 }
    ]
}
"#;
