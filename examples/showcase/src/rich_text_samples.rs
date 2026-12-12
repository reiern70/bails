//! The texts the rich text editor page starts with: Advanced Widgets' article and notes, and HTML from anywhere to
//! clean.

/// The article, as the editor writes it: headings, marks, a link, the palettes, a table, a task list, a quote, an
/// alignment and a code block, as Tiptap writes them.
pub const ARTICLE: &str = concat!(
    "<h2>Field notes from the coast</h2>",
    "<p>The tide came in <strong>early</strong> this morning, and with it a crowd of ",
    "<em>oystercatchers</em> working the mud flats. Read more about them on ",
    "<a target=\"_blank\" href=\"https://en.wikipedia.org/wiki/Oystercatcher\" ",
    "rel=\"noopener noreferrer nofollow\">Wikipedia</a>.</p>",
    "<p>The mud smelled of H<sub>2</sub>S, over flats of some 3 km<sup>2</sup>.</p>",
    "<p>Their bills are <span class=\"antilia-color-orange\">bright orange</span>, the sea was ",
    "<span class=\"antilia-color-blue\">calm</span>, and the ",
    "<mark class=\"antilia-background-yellow\">best spot</mark> is past the ",
    "<span class=\"antilia-color-gray\"><mark class=\"antilia-background-green\">old pier",
    "</mark></span>.</p>",
    "<h3>What we counted</h3>",
    "<table><tbody><tr><th><p>Bird</p></th><th class=\"antilia-text-right\"><p>Count</p></th></tr>",
    "<tr><td><p>Oystercatcher</p></td><td class=\"antilia-text-right\"><p>42</p></td></tr>",
    "<tr><td><p>Curlew</p></td><td class=\"antilia-text-right\"><p>7</p></td></tr>",
    "<tr><td><p>Little egret</p></td><td class=\"antilia-text-right\"><p>3</p></td></tr>",
    "</tbody></table>",
    "<h3>To do</h3>",
    "<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"true\"><label>",
    "<input type=\"checkbox\" checked=\"checked\"><span></span></label><div><p>Check the nets</p>",
    "</div></li><li data-type=\"taskItem\" data-checked=\"false\"><label><input type=\"checkbox\">",
    "<span></span></label><div><p>Send the counts to the society</p></div></li></ul>",
    "<blockquote><p>The sea, once it casts its spell, holds one in its net of wonder forever.",
    "</p></blockquote>",
    "<p class=\"antilia-text-center\"><s>Rain</s> Sun expected tomorrow, so we go out at ",
    "<code>06:30</code>.</p>",
    "<pre><code class=\"language-java\">/** A bird we saw, and how many. */\n",
    "record Sighting(String bird, int count) {\n",
    "    static int total(List&lt;Sighting&gt; all) {\n",
    "        return all.stream().mapToInt(Sighting::count).sum(); // 52\n",
    "    }\n",
    "}</code></pre><p></p>",
);

/// The notes, in Markdown: a heading, marks, a link, the lists and a quote.
pub const NOTES: &str = concat!(
    "# Packing list\n",
    "\n",
    "For the **weekend** on the coast:\n",
    "\n",
    "- Binoculars\n",
    "- A *warm* jacket\n",
    "- The [tide tables](https://en.wikipedia.org/wiki/Tide_table)\n",
    "\n",
    "1. Leave at six\n",
    "2. Coffee at the harbour\n",
    "\n",
    "> Check the forecast the night before.\n",
);

/// HTML from anywhere: a script, handlers, a link to `javascript:`, a style covering the page, a frame, a class of
/// the page's own and a color of its own, beside what the editor writes.
pub const UNSAFE: &str = concat!(
    "<h2 onclick=\"alert('heading')\">A heading that runs a script when clicked</h2>\n",
    "<p>Some <b>bold</b> text, then a script:</p>\n",
    "<script>alert('script')</script>\n",
    "<p><img src=\"favicon.svg\" width=\"24\" height=\"24\" onload=\"alert('image')\"> ",
    "An image that runs a script once it loaded.</p>\n",
    "<p><a href=\"javascript:alert('link')\">A link that runs a script</a> and ",
    "<a href=\"https://example.org\" target=\"_blank\">one that does not</a>.</p>\n",
    "<p style=\"color: red; position: fixed; inset: 0\">A paragraph styled to cover the page.</p>\n",
    "<iframe src=\"https://example.org\"></iframe>\n",
    "<p class=\"antilia-text-center evil\">A class of the page's own, and an alignment.</p>\n",
    "<p><span class=\"antilia-color-green\">A color of the palette</span>, ",
    "<span style=\"color: #ff00ff\">a color of its own</span> and ",
    "<mark class=\"antilia-background-yellow\">a background</mark>.</p>\n",
    "<p class=\"antilia-text-right\">Aligned to the right.</p>",
);

/// The text of the writing case: words its proofreader finds, and a mention.
pub const WRITING: &str = concat!(
    "<h2>Writing, checked as you type</h2>",
    "<p>Teh proofreader of this page knows a few words spelled wrong: recieve, seperate, definately. ",
    "It sees a word said said twice, and&nbsp; two blanks between words.</p>",
    "<p>Ask <span class=\"antilia-mention\" data-mention=\"people\" data-id=\"ada\">@Ada Lovelace</span> ",
    "what she thinks.</p>",
);
