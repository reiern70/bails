const languages = (window.antiliaCodeLanguages ??= new Map());

languages.set("shout", {
    language: async (kit) => {
        await new Promise((done) => setTimeout(done, 50));
        const words = kit.StreamLanguage.define({
            token(stream) {
                if (stream.match(/^LOUD\b/)) {
                    return "keyword";
                }
                stream.next();
                return null;
            },
        });
        return new kit.LanguageSupport(words, [kit.indentUnit.of("  ")]);
    },
    otherNames: ["Yell", "s++"],
});
languages.set("broken", () => Promise.reject(new Error("gone")));
document.dispatchEvent(new Event("antilia-code-languages"));
