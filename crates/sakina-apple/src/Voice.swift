#if os(macOS)
import AppKit
import AVFoundation
import Speech

// Only the Quick note panel can own a session. Keep audio and its lifetime on the Mac.
private var currentVoice: QuickVoice?
public typealias VoiceCallback = @convention(c) (UInt64, Int32, UnsafePointer<CChar>) -> Void

@_cdecl("sakina_voice_start")
public func voiceStart(_ id: UInt64, _ callback: @escaping VoiceCallback) {
    DispatchQueue.main.async {
        currentVoice?.finish()
        let voice = QuickVoice(id, callback)
        currentVoice = voice
        voice.authorize()
    }
}

@_cdecl("sakina_voice_stop")
public func voiceStop(_ id: UInt64) {
    DispatchQueue.main.async {
        if currentVoice?.id == id { currentVoice?.stop() }
    }
}

private final class QuickVoice {
    let id: UInt64
    let send: VoiceCallback
    let recognizer = SFSpeechRecognizer()
    let engine = AVAudioEngine()
    let request = SFSpeechAudioBufferRecognitionRequest()
    var task: SFSpeechRecognitionTask?
    var transcript = ""
    var tapping = false

    init(_ id: UInt64, _ send: @escaping VoiceCallback) {
        self.id = id
        self.send = send
    }

    func authorize() {
        guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil,
              Bundle.main.object(forInfoDictionaryKey: "NSSpeechRecognitionUsageDescription") != nil else {
            return finish("Open the installed Sakina app to use the microphone.")
        }
        guard recognizer?.supportsOnDeviceRecognition == true else {
            return finish("On-device speech is unavailable for this language. Try the Mac dictation key.")
        }
        SFSpeechRecognizer.requestAuthorization { [weak self] status in
            DispatchQueue.main.async {
                guard let self, currentVoice === self else { return }
                guard status == .authorized else {
                    return self.finish("Allow Sakina in System Settings → Privacy & Security → Speech Recognition.")
                }
                AVCaptureDevice.requestAccess(for: .audio) { [weak self] granted in
                    DispatchQueue.main.async {
                        guard let self, currentVoice === self else { return }
                        guard granted else {
                            return self.finish("Allow Sakina in System Settings → Privacy & Security → Microphone.")
                        }
                        self.listen()
                    }
                }
            }
        }
    }

    func listen() {
        guard NSApp.keyWindow != nil else { return finish("Click the mic again when Quick note is active.") }
        guard let recognizer, recognizer.isAvailable else {
            return finish("Speech recognition is unavailable. Try again or type here.")
        }
        let input = engine.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0 else {
            return finish("Choose a microphone in System Settings → Sound → Input.")
        }
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = true
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { [request] buffer, _ in
            request.append(buffer)
        }
        tapping = true
        do { try engine.start() } catch {
            return finish("Couldn’t start the microphone. Check Sound → Input and try again.")
        }
        send(id, 1, "")
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            DispatchQueue.main.async {
                guard let self, currentVoice === self else { return }
                if let result {
                    self.transcript = result.bestTranscription.formattedString
                    self.transcript.withCString { self.send(self.id, 1, $0) }
                }
                if error != nil || result?.isFinal == true {
                    self.finish(self.transcript.isEmpty ? "No speech recognized. Check your microphone and try again." : "")
                }
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 60) { [weak self] in self?.finish() }
    }

    func stop() {
        guard tapping else { return finish() }
        endAudio()
        // Allow the recognizer to finalize the last words, without leaving the mic on.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak self] in
            guard let self else { return }
            self.finish(self.transcript.isEmpty ? "No speech recognized. Try again." : "")
        }
    }

    func endAudio() {
        guard tapping else { return }
        tapping = false
        engine.stop()
        engine.inputNode.removeTap(onBus: 0)
        request.endAudio()
    }

    func finish(_ error: String = "") {
        guard currentVoice === self else { return }
        currentVoice = nil
        endAudio()
        task?.cancel()
        error.withCString { send(id, 0, $0) }
    }
}
#endif
