// The grammar of a log, the page's own, which the code editors in the language "log" highlight once it is added.

const TOKENS = [
    [/^\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2}(?:[.,]\d+)?/, "number"],
    [/^(?:ERROR|FATAL|SEVERE)\b/, "invalid"],
    [/^WARN(?:ING)?\b/, "meta"],
    [/^(?:INFO|DEBUG|TRACE|FINE)\b/, "keyword"],
    [/^\[[^\]\n]*\]/, "comment"],
    [/^"(?:[^"\\]|\\.)*(?:"|$)/, "string"],
    [/^[A-Z][\w$]*(?:Exception|Error)\b/, "typeName"],
    [/^at\b/, "keyword"],
    [/^\d+(?:\.\d+)?/, "number"],
];

const log = {
    token(stream) {
        if (stream.eatSpace()) {
            return null;
        }
        for (const [pattern, kind] of TOKENS) {
            if (stream.match(pattern)) {
                return kind;
            }
        }
        // a word, or a sign, of no kind: the next token starts after it, never inside a word
        if (!stream.match(/^[\w$]+/)) {
            stream.next();
        }
        return null;
    },
};

window.antiliaCodeLanguages ??= new Map();
window.antiliaCodeLanguages.set("log", log);
document.dispatchEvent(new Event("antilia-code-languages"));
