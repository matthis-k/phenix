import QtQml

// Every question gets a new window, so nothing typed can carry over.
Instantiator {
    required property SecretPrompter prompter

    model: prompter.current ? [prompter.current] : []
    delegate: PromptWindow {
        required property SecretRequest modelData
        request: modelData
    }
}
