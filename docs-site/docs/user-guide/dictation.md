# Dictating to the assistant

Say the request instead of typing it. Press the microphone beside **Send**, speak, and press it again: the words are written into the message box where the cursor is. Read them over, change what you like, and send. Dictation never sends by itself: your words are sent only when you press **Send**.

- **Click** the microphone to start and again to stop, or **hold it down** while you speak and let go.
- **Hold Alt+V** (Option+V on a Mac) from anywhere in the editor. It is in the list of [keyboard shortcuts](timeline-and-transcript.md#timeline), where you can change it.
- **Esc** or **Discard** throws the recording away.
- Speak once it says **Listening**. A Bluetooth headset needs a second or two to start.
- A recording ends by itself after five minutes, and its words are kept.

## Send while you speak

Press **Send** (or Enter) in the message box while it is still recording, and the recording ends, is written down and is sent with what you had typed, once. You do not get to read the words first.

It is not sent, and the draft stays in the box, when:

- the recording can't be read, or no words are heard,
- the box is too full for all of the words,
- you change the text while it is being written down, or move to another chat,
- you press **Esc**, **Discard** or **Cancel**.

The microphones in other boxes only write the words down.

The same microphone is in the answer and **Revise** boxes in **Review**, in **What to pay attention to** when you study a style, and in **Make a video**.

## Where your voice goes

The recording goes to your own OpenCutRoom, which writes it down with the same transcriber it uses for footage: the built-in Whisper, or your OpenTranscribe engine when one is set up. The recording is deleted once it has been read. No cloud service hears it. The words become part of your message, and reach the assistant's model only when you send it.

The first dictation on a new install downloads a speech model (190 MB), so it takes longer.

## When the microphone does not work

### "This one is plain HTTP"

Browsers give a page the microphone only when it is secure: opened over HTTPS, or on the computer that runs it. An address such as `http://192.0.2.10:5673` is neither. You can:

- open `http://127.0.0.1:5673` on the computer that runs OpenCutRoom, or
- turn on [HTTPS](../installation/security.md#https-on-the-home-network), one line in `.env`, and open the `https://` address, or
- use your computer's own dictation (below), which needs none of this.

### "The microphone is blocked"

Allow it for the page (the icon beside the address, then **Microphone**). Then check the computer's own switch:

- **macOS:** System Settings, Privacy & Security, Microphone.
- **Windows:** Settings, Privacy & security, Microphone, including the one for desktop apps.

### Your computer's own dictation

It types into any text box, this one included:

- **macOS:** press the microphone key, or Edit, Start Dictation.
- **Windows:** press Windows+H.
- **Phones and tablets:** the microphone on the keyboard.

Where the sound goes is then up to that system.
