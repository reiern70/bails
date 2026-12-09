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
