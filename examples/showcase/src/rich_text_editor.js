// The button sending the HTML from anywhere as the text of the editor, past the editor, as a request made by hand
// would: before the form is read, the editor's text area takes the HTML of the field it names as it is.

document.addEventListener(
    "click",
    (event) => {
        const button = event.target instanceof Element ? event.target.closest("[data-rich-text-demo-unsafe]") : null;
        const unsafe = button && document.getElementById(button.dataset.richTextDemoUnsafe);
        const field = button?.form?.querySelector("textarea.antilia-rich-text-editor-field");
        if (unsafe instanceof HTMLTextAreaElement && field instanceof HTMLTextAreaElement) {
            field.value = unsafe.value;
        }
    },
    true,
);

// The features of the page's own (#559), which the server names in the article's options: the keys of the keyboard,
// <kbd>, with their tool and Ctrl+Shift+K; and the outline, telling the server the headings as they change.

const MOST_HEADINGS = 50;
const MOST_HEADING = 200;

const keys = (kit) => ({
    extension: kit.Mark.create({
        name: "kbd",
        parseHTML: () => [{ tag: "kbd" }],
        renderHTML: ({ HTMLAttributes }) => ["kbd", kit.mergeAttributes(HTMLAttributes), 0],
        addKeyboardShortcuts() {
            return { "Mod-Shift-k": () => this.editor.commands.toggleMark("kbd") };
        },
    }),
    run: (editor) => editor.chain().focus().toggleMark("kbd").run(),
    active: (editor) => editor.isActive("kbd"),
});

const headingsOf = (doc) => {
    const headings = [];
    doc.descendants((node) => {
        if (node.type.name === "heading" && headings.length < MOST_HEADINGS) {
            const text = node.textContent.replace(/\s+/g, " ").trim().slice(0, MOST_HEADING);
            if (text) {
                headings.push(text);
            }
        }
        return node.type.name !== "heading";
    });
    return headings;
};

const outline = (kit) => {
    let told = null;
    return {
        extension: kit.Extension.create({
            name: "outline",
            onCreate() {
                told = JSON.stringify(headingsOf(this.editor.state.doc));
            },
            onUpdate() {
                const headings = headingsOf(this.editor.state.doc);
                const now = JSON.stringify(headings);
                if (now !== told) {
                    told = now;
                    kit.send("outline", { headings });
                }
            },
        }),
    };
};

window.antiliaRichTextExtensions ??= new Map();
window.antiliaRichTextExtensions.set("kbd", keys);
window.antiliaRichTextExtensions.set("outline", outline);
document.dispatchEvent(new Event("antilia-rich-text-extensions"));

// What the page alone shows: a star in its title while the article has changes not saved, and how many characters the
// notes have once the user changed them.

let notesBefore = null;

const tell = () => {
    const modified = document.querySelector("[data-rich-text-demo-modified]")?.dataset.richTextDemoModified === "true";
    const title = document.title.replace(/^\* /, "");
    const shown = modified ? `* ${title}` : title;
    if (document.title !== shown) {
        document.title = shown;
    }
    const counter = document.querySelector("[data-rich-text-demo-count]");
    const notes = document.querySelector("#rich-text-notes .antilia-rich-text-text");
    if (counter && notes) {
        const characters = notes.textContent.length;
        notesBefore ??= characters;
        if (characters !== notesBefore || counter.textContent) {
            const said = counter.dataset.richTextDemoCount.replace("{0}", String(characters));
            if (counter.textContent !== said) {
                counter.textContent = said;
            }
        }
    }
};

const demo = document.querySelector(".rich-text-demo");
if (demo) {
    new MutationObserver(tell).observe(demo, {
        subtree: true,
        childList: true,
        characterData: true,
        attributeFilter: ["data-rich-text-demo-modified"],
    });
    tell();
}
