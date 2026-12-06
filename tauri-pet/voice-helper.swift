import AVFoundation
import Foundation
import Speech

// Lightweight macOS native Chinese/English speech-to-text helper bundled as AgyPetVoice.app.
// Writes JSON result to ~/.antigravity/run/voice-result.json and exits cleanly.

struct VoiceResult: Codable {
    let ok: Bool
    let text: String
    let error: String
}

func resultFileURL() -> URL {
    if CommandLine.arguments.count > 1 && !CommandLine.arguments[1].isEmpty {
        let custom = URL(fileURLWithPath: CommandLine.arguments[1])
        try? FileManager.default.createDirectory(at: custom.deletingLastPathComponent(), withIntermediateDirectories: true)
        return custom
    }
    let home = FileManager.default.homeDirectoryForCurrentUser
    let runDir = home.appendingPathComponent(".antigravity/run", isDirectory: true)
    try? FileManager.default.createDirectory(at: runDir, withIntermediateDirectories: true)
    return runDir.appendingPathComponent("voice-result.json")
}

func writeResultAndExit(ok: Bool, text: String = "", error: String = "", code: Int32 = 0) -> Never {
    let payload = VoiceResult(ok: ok, text: text, error: error)
    if let data = try? JSONEncoder().encode(payload) {
        try? data.write(to: resultFileURL(), options: .atomic)
    }
    if ok {
        print(text)
    } else if !error.isEmpty {
        fputs("ERROR:\(error)\n", stderr)
    }
    fflush(stdout)
    fflush(stderr)
    exit(code)
}

final class VoiceCapture: @unchecked Sendable {
    private let audioEngine = AVAudioEngine()
    private let recognizer: SFSpeechRecognizer? =
        SFSpeechRecognizer(locale: Locale(identifier: "zh-CN")) ?? SFSpeechRecognizer()
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var task: SFSpeechRecognitionTask?
    private var latestText = ""
    private var silenceTimer: DispatchSourceTimer?
    private var finished = false
    private let lock = NSLock()

    func start() {
        SFSpeechRecognizer.requestAuthorization { status in
            guard status == .authorized else {
                writeResultAndExit(ok: false, error: "SPEECH_DENIED", code: 2)
            }
            AVCaptureDevice.requestAccess(for: .audio) { granted in
                guard granted else {
                    writeResultAndExit(ok: false, error: "MIC_DENIED", code: 3)
                }
                DispatchQueue.main.async {
                    self.beginRecording()
                }
            }
        }
    }

    private func beginRecording() {
        guard let recognizer, recognizer.isAvailable else {
            writeResultAndExit(ok: false, error: "RECOGNIZER_UNAVAILABLE", code: 4)
        }

        let inputNode = audioEngine.inputNode
        let format = inputNode.outputFormat(forBus: 0)
        guard format.sampleRate > 0 && format.channelCount > 0 else {
            writeResultAndExit(ok: false, error: "NO_AUDIO_INPUT", code: 5)
        }

        let req = SFSpeechAudioBufferRecognitionRequest()
        req.shouldReportPartialResults = true

        lock.lock()
        self.request = req
        lock.unlock()

        inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
            req.append(buffer)
        }

        audioEngine.prepare()
        do {
            try audioEngine.start()
        } catch {
            writeResultAndExit(ok: false, error: "AUDIO_START_FAILED", code: 5)
        }

        DispatchQueue.global().asyncAfter(deadline: .now() + 12.0) {
            self.finish()
        }
        resetSilenceTimer(seconds: 5.0)

        let recTask = recognizer.recognitionTask(with: req) { [weak self] result, error in
            guard let self else { return }
            if let result {
                let text = result.bestTranscription.formattedString.trimmingCharacters(in: .whitespacesAndNewlines)
                if !text.isEmpty {
                    self.lock.lock()
                    self.latestText = text
                    self.lock.unlock()
                    self.resetSilenceTimer(seconds: 1.8)
                }
                if result.isFinal {
                    self.finish()
                }
            }
            if error != nil {
                self.finish()
            }
        }
        lock.lock()
        self.task = recTask
        lock.unlock()
    }

    private func resetSilenceTimer(seconds: Double) {
        lock.lock()
        silenceTimer?.cancel()
        let timer = DispatchSource.makeTimerSource(queue: DispatchQueue.global())
        timer.schedule(deadline: .now() + seconds)
        timer.setEventHandler { [weak self] in
            self?.finish()
        }
        silenceTimer = timer
        timer.resume()
        lock.unlock()
    }

    private func finish() {
        lock.lock()
        if finished {
            lock.unlock()
            return
        }
        finished = true
        silenceTimer?.cancel()
        let finalStr = latestText
        let req = request
        let recTask = task
        request = nil
        task = nil
        lock.unlock()

        audioEngine.stop()
        audioEngine.inputNode.removeTap(onBus: 0)
        req?.endAudio()
        recTask?.cancel()

        writeResultAndExit(ok: true, text: finalStr, code: 0)
    }
}

let capture = VoiceCapture()
capture.start()
RunLoop.main.run()
