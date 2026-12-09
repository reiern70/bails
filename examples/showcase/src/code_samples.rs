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
        name: "shapes.ts",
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
        name: "server.log",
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
import java.util.ArrayList;
import java.util.List;

/**
 * An order: its lines and what they come to.
 */
public class Order
{
    private final List<Line> lines = new ArrayList<>();

    /** A line: a product, how many of it and its price. */
    public record Line(String product, int quantity, BigDecimal price)
    {
        BigDecimal total()
        {
            return price.multiply(BigDecimal.valueOf(quantity));
        }
    }

    public Order add(String product, int quantity, BigDecimal price)
    {
        if (quantity <= 0)
        {
            throw new IllegalArgumentException("a line orders one at least");
        }
        lines.add(new Line(product, quantity, price));
        return this;
    }

    public BigDecimal total()
    {
        return lines.stream().map(Line::total).reduce(BigDecimal.ZERO, BigDecimal::add);
    }
}
"#;

const JAVASCRIPT: &str = r#"// Counts the words of a text and tells the most frequent ones.
export function countWords(text) {
    const counts = new Map();
    for (const word of text.toLowerCase().match(/[\p{L}']+/gu) ?? []) {
        counts.set(word, (counts.get(word) ?? 0) + 1);
    }
    return counts;
}

export function mostFrequent(text, howMany = 3) {
    return [...countWords(text)]
        .sort(([, a], [, b]) => b - a)
        .slice(0, howMany)
        .map(([word, count]) => `${word} (${count})`);
}

console.log(mostFrequent('the cat and the hat and the bat'));
"#;

const TYPESCRIPT: &str = r#"interface Point {
    readonly x: number;
    readonly y: number;
}

type Shape =
    | { kind: 'circle'; centre: Point; radius: number }
    | { kind: 'rectangle'; corner: Point; width: number; height: number };

/** The area of a shape. */
export function area(shape: Shape): number {
    switch (shape.kind) {
        case 'circle':
            return Math.PI * shape.radius ** 2;
        case 'rectangle':
            return shape.width * shape.height;
    }
}

const shapes: Shape[] = [
    { kind: 'circle', centre: { x: 0, y: 0 }, radius: 2 },
    { kind: 'rectangle', corner: { x: 1, y: 1 }, width: 3, height: 4 },
];
console.log(shapes.map(area).reduce((sum, each) => sum + each, 0).toFixed(2));
"#;

const JSON: &str = r#"{
    "name": "shop",
    "version": "1.4.0",
    "private": true,
    "scripts": {
        "build": "tsc -p .",
        "test": "node --test"
    },
    "dependencies": {
        "decimal.js": "^10.4.3"
    },
    "engines": {
        "node": ">=20"
    }
}
"#;

const MARKDOWN: &str = r#"# Shop

A small shop: **orders**, their *lines* and what they come to.

## Getting started

1. Install the dependencies.
2. Run the tests.

```java
Order order = new Order().add("Tea", 2, new BigDecimal("3.50"));
```

| Product | Price |
| ------- | ----: |
| Tea     |  3.50 |
| Coffee  |  4.20 |

- [x] Orders
- [ ] Invoices

> Prices are in euros.
"#;

const LOG: &str = r#"2026-12-09 09:14:02.118 INFO  [main] Shop starting on port 8080
2026-12-09 09:14:02.731 DEBUG [main] Loaded 42 products from "products.json"
2026-12-09 09:14:03.005 INFO  [main] Shop started in 887 ms
2026-12-09 09:20:41.552 WARN  [worker-3] Order 1187 took 1250 ms to price
2026-12-09 09:21:07.904 ERROR [worker-1] Order 1190 failed: "card declined"
IllegalStateException: payment refused
    at com.example.shop.Payments.charge(Payments.java:88)
    at com.example.shop.Orders.pay(Orders.java:41)
2026-12-09 09:21:08.010 INFO  [worker-1] Order 1190 put back in the basket
"#;

/// The files the third case opens in tabs: the keys of their samples.
pub const FILES: [&str; 4] = ["java", "javascript", "json", "markdown"];

/// The name of the notes in Markdown the second case shows beside their preview.
pub const NOTES_NAME: &str = "CHANGES.md";

/// The notes in Markdown, as the page starts them.
pub const NOTES: &str = r#"# What changed

The **orders** page now shows *each line* as it is typed: write on the left, read on the
right, and open [the other demos](/) in a new tab.

## In this release

- [x] Orders total themselves as they are typed
- [x] A ~~printed~~ live preview of the notes
- [ ] Discounts per customer, next time

| Part | Before | Now |
|:--|:-:|--:|
| Totals | on save | as you type |
| Preview | none | beside the text |

## Totalling an order

```java
BigDecimal total = lines.stream()
    .map(Line::total)
    .reduce(BigDecimal.ZERO, BigDecimal::add);
```

> Markup such as <em>this</em> shows as text: the preview never runs what it shows.

---

1. Write on the left
2. Read on the right
3. Save with `Ctrl+S`

## In step with the editor

Tick *Keep the preview in step* and the preview follows where you are: move the cursor,
type or scroll the notes, and the matching part of the preview comes into view. Untick it,
and each side scrolls on its own.

### When the notes grow

The longer the notes, the more it helps: on its own the preview often shows another part than
the one being written; in step, the heading you write under stays in sight beside you.
"#;

/// The name of the settings in JSON the fourth case checks as the user leaves them.
pub const SETTINGS_NAME: &str = "settings.json";

/// The settings in JSON, as the page starts them.
pub const SETTINGS: &str = r#"{
    "theme": "harbour",
    "editor": {
        "tabSize": 4,
        "wrap": false,
        "languages": ["java", "json", "markdown"]
    },
    "saveOnLeave": true,
    "recent": [
        { "file": "Order.java", "line": 18 },
        { "file": "package.json", "line": 2 }
    ]
}
"#;
