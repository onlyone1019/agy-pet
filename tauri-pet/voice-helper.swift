import AVFoundation
import Foundation
import Speech

// Lightweight macOS native Chinese/English speech-to-text helper.
// Requires embedded Info.plist (__TEXT,__info_plist) with NSMicrophoneUsageDescription
// and NSSpeechRecognitionUsageDescription.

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
                fputs("ERROR:SPEECH_DENIED\n", stderr)
                exit(2)
            }
            AVCaptureDevice.requestAccess(for: .audio) { granted in
                guard granted else {
                    fputs("ERROR:MIC_DENIED\n", stderr)
                    exit(3)
                }
                DispatchQueue.main.async {
                    self.beginRecording()
                }
            }
        }
    }

    private func beginRecording() {
        guard let recognizer, recognizer.isAvailable else {
            fputs("ERROR:RECOGNIZER_UNAVAILABLE\n", stderr)
            exit(4)
        }

        let inputNode = audioEngine.inputNode
        let format = inputNode.outputFormat(forBus: 0)
        guard format.sampleRate > 0 && format.channelCount > 0 else {
            fputs("ERROR:NO_AUDIO_INPUT\n", stderr)
            exit(5)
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
            fputs("ERROR:AUDIO_START_FAILED\n", stderr)
            exit(5)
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

        print(finalStr)
        fflush(stdout)
        exit(0)
    }
}

let capture = VoiceCapture()
capture.start()
RunLoop.main.run()
