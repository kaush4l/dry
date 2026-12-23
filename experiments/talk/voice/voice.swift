// voice.swift: macOS's own ear and voice, tried on sound FILES made with `say`. Nothing is played and
// no microphone is opened: a file is fed at the speed it would be heard, and the voice's sound goes
// into buffers that are counted, not heard.
//
//   voice hear FILE…            partial text, pauses, and when the turn ends
//   voice ends FILE…            each rule for the end of a turn, on every file
//   voice speak VOICE…          how long until a voice's first sound
//   voice turn FILE… [voice=…]  end of speech → speaker's model → first sound. With APPLE=1 the
//                               speaker is macOS's own model (`fm serve --port 8890`)
//   voice barge FILE            the person begins while the voice speaks: how fast it is silent
import AVFAudio
import Foundation
import Speech

let rate = 16_000.0
let frame = 320  // 20 ms
func now() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e6 }
func tell(_ words: String) { print(words); fflush(stdout) }

/// Speech is found by loudness alone. Real rooms need Silero or Apple's SpeechDetector; files from
/// `say` are silent between words, so this shows the timing, not how well it does in noise.
func isLoud(_ samples: ArraySlice<Float>) -> Bool {
    let sum = samples.reduce(Float(0)) { $0 + $1 * $1 }
    return (sum / Float(max(samples.count, 1))).squareRoot() > 0.006
}

func samples(_ path: String) throws -> [Float] {
    let file = try AVAudioFile(forReading: URL(fileURLWithPath: path))
    guard file.processingFormat.sampleRate == rate, let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(file.length)) else {
        throw NSError(domain: "\(path): 16 kHz wanted", code: 1)
    }
    try file.read(into: buffer)
    return Array(UnsafeBufferPointer(start: buffer.floatChannelData![0], count: Int(buffer.frameLength)))
}

func buffer(_ samples: ArraySlice<Float>, _ format: AVAudioFormat) -> AVAudioPCMBuffer {
    let made = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(samples.count))!
    made.frameLength = AVAudioFrameCount(samples.count)
    for (n, sample) in samples.enumerated() { made.int16ChannelData![0][n] = Int16(max(-1, min(1, sample)) * 32767) }
    return made
}

/// What was heard so far. An actor: one thing at a time changes it (Java: every method synchronized).
actor Heard {
    var settled = ""
    var guess = ""
    var firstPartial: Double?
    var partials = 0
    func take(_ text: String, isFinal: Bool) {
        if firstPartial == nil { firstPartial = now() }
        partials += 1
        if isFinal { settled += text; guess = "" } else { guess = text }
    }
    var text: String { (settled + guess).trimmingCharacters(in: .whitespaces) }
    /// The transcriber writes a full stop where the words sound finished.
    var isSentence: Bool { text.last.map { ".?!".contains($0) } ?? false }
}

struct Turn {
    var ended = 0.0
    /// When the last loud 20 ms were heard.
    var lastLoud = 0.0
    var firstLoud = 0.0
    var atEnd = ""
    var settled = ""
    var settledAfter = 0.0
    var firstPartial = 0.0
    /// What was heard when it took a pause for the end.
    var cutIns: [String] = []
}

/// Feeds the file as it would be heard, then silence, until the turn ends: after `quick` ms of
/// silence when the words so far are a sentence, else after `slow`. Left alone, the transcriber gives
/// its words about once a second; so a pause of `quick` has it settle what it has (`finalize`).
func hear(_ path: String, quick: Double, slow: Double, settles: Bool = true, log: Bool) async throws -> Turn {
    let transcriber = SpeechTranscriber(locale: Locale(identifier: "en_US"), transcriptionOptions: [], reportingOptions: [.volatileResults, .fastResults], attributeOptions: [])
    let detector = SpeechDetector(detectionOptions: .init(sensitivityLevel: .medium), reportResults: true)
    let analyzer = SpeechAnalyzer(modules: [transcriber, detector])
    let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber, detector])!
    try await analyzer.prepareToAnalyze(in: format)
    let heard = Heard()
    let (stream, feed) = AsyncStream<AnalyzerInput>.makeStream()
    try await analyzer.start(inputSequence: stream)
    let began = now()
    let reading = Task {
        for try await result in transcriber.results {
            await heard.take(String(result.text.characters), isFinal: result.isFinal)
            if log { tell(String(format: "%7.0f  %@ %@", now() - began, result.isFinal ? "final  " : "partial", String(result.text.characters))) }
        }
    }
    let detecting = Task {
        for try await result in detector.results where log {
            tell(String(format: "%7.0f  Apple's detector: speech %@ at %.0f–%.0f ms", now() - began, result.speechDetected ? "yes" : "no", result.range.start.seconds * 1000, result.range.end.seconds * 1000))
        }
    }
    let sound = try samples(path) + [Float](repeating: 0, count: Int(rate * 3))
    var turn = Turn()
    var lastLoud: Double?
    var isSettling = false
    for at in stride(from: 0, to: sound.count - frame, by: frame) {
        let due = began + Double(at + frame) / rate * 1000
        let wait = due - now()
        if wait > 0 { try await Task.sleep(nanoseconds: UInt64(wait * 1e6)) }
        let piece = sound[at..<at + frame]
        feed.yield(AnalyzerInput(buffer: buffer(piece, format)))
        if isLoud(piece) {
            if turn.firstLoud == 0 { turn.firstLoud = due }
            lastLoud = due
            isSettling = false
            continue
        }
        guard let last = lastLoud else { continue }
        if settles, due - last >= quick, !isSettling {
            isSettling = true
            let fed = CMTime(value: CMTimeValue(at + frame), timescale: CMTimeScale(rate))
            // Fails when only silence was left to settle: then there is nothing to settle.
            Task { try? await analyzer.finalize(through: fed) }
        }
        let isSentence = await heard.isSentence
        guard due - last >= (isSentence ? quick : slow) else { continue }
        (turn.ended, turn.lastLoud, turn.atEnd) = (now(), last, await heard.text)
        let isMoreToCome = sound[at...].contains { abs($0) > 0.02 }
        if !isMoreToCome { break }
        turn.cutIns.append(turn.atEnd)
        lastLoud = nil
    }
    feed.finish()
    // The same here: both fail with RecogRejected when all words were settled before.
    try? await analyzer.finalizeAndFinishThroughEndOfInput()
    try? await reading.value
    detecting.cancel()
    turn.settled = await heard.text
    turn.settledAfter = now() - turn.ended
    turn.firstPartial = (await heard.firstPartial ?? 0) - turn.firstLoud
    if log {
        tell(String(format: "speech %.0f–%.0f ms; first partial %.0f ms after it began; turn ended %.0f ms after it ended, with “%@”; settled %.0f ms later: “%@”; cut in %d times", turn.firstLoud - began, turn.lastLoud - began, turn.firstPartial, turn.ended - turn.lastLoud, turn.atEnd, turn.settledAfter, turn.settled, turn.cutIns.count))
    }
    return turn
}

/// The samples of a buffer the voice made, whichever way it wrote them.
func floats(_ made: AVAudioPCMBuffer) -> [Float] {
    let count = Int(made.frameLength)
    if let loud = made.floatChannelData { return Array(UnsafeBufferPointer(start: loud[0], count: count)) }
    if let loud = made.int16ChannelData { return UnsafeBufferPointer(start: loud[0], count: count).map { Float($0) / 32768 } }
    return []
}

/// Words turned into sound in buffers: when the first sound came, all of it, and where each word is.
final class Voice: NSObject, AVSpeechSynthesizerDelegate, @unchecked Sendable {
    struct Made {
        var first = 0.0
        var all = 0.0
        var rate = 22_050.0
        var sound: [Float] = []
        var marks: [(Double, NSRange)] = []
        var seconds: Double { Double(sound.count) / rate }
    }
    private let synthesizer = AVSpeechSynthesizer()
    private var made = Made()
    private var began = 0.0
    private var done: CheckedContinuation<Made, Never>?

    func make(_ words: String, _ voice: AVSpeechSynthesisVoice?) async -> Made {
        let utterance = AVSpeechUtterance(string: words)
        utterance.voice = voice
        synthesizer.delegate = self
        (made, began) = (Made(), now())
        return await withCheckedContinuation { waiting in
            done = waiting
            synthesizer.write(utterance, toBufferCallback: { buffer in
                guard let buffer = buffer as? AVAudioPCMBuffer else { return }
                self.made.rate = buffer.format.sampleRate
                let sound = floats(buffer)
                // Silence before the first sound is waited for too.
                if self.made.first == 0, let at = sound.firstIndex(where: { abs($0) > 0.01 }) {
                    self.made.first = now() - self.began + Double(self.made.sound.count + at) / self.made.rate * 1000
                }
                self.made.sound += sound
            }, toMarkerCallback: { marks in
                for mark in marks where mark.mark == .word { self.made.marks.append((Double(mark.byteSampleOffset), mark.textRange)) }
            })
        }
    }

    /// The last buffer is not marked as the last: only this says so.
    func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        made.all = now() - began
        done?.resume(returning: made)
        done = nil
    }
}

func voiceNamed(_ name: String) -> AVSpeechSynthesisVoice? {
    let voices = AVSpeechSynthesisVoice.speechVoices().filter { $0.language.hasPrefix("en") }
    return voices.first { $0.name.hasPrefix(name) && $0.identifier.contains("com.apple.voice") } ?? voices.first { $0.name.hasPrefix(name) }
}

let isApples = ProcessInfo.processInfo.environment["APPLE"] != nil

/// The speaker's model, its words as they come; until `each` says it has enough.
func ask(_ prompt: String, _ each: (String) -> Bool) async throws {
    var request = URLRequest(url: URL(string: "http://127.0.0.1:\(isApples ? 8890 : 8873)/v1/chat/completions")!)
    request.httpMethod = "POST"
    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    var body: [String: Any] = ["model": isApples ? "system" : "Muse-Glimmer-1.5-30B-oQ4e-q4q8", "messages": [["role": "user", "content": prompt]], "temperature": 0.2, "max_tokens": 80, "stream": true]
    if !isApples { body["chat_template_kwargs"] = ["reasoning_effort": "none"] }
    request.httpBody = try JSONSerialization.data(withJSONObject: body)
    let (bytes, _) = try await URLSession.shared.bytes(for: request)
    for try await line in bytes.lines where line.hasPrefix("data: {") {
        let event = try JSONSerialization.jsonObject(with: Data(line.dropFirst(6).utf8)) as? [String: Any]
        let choice = (event?["choices"] as? [[String: Any]])?.first
        if let words = (choice?["delta"] as? [String: Any])?["content"] as? String, !words.isEmpty, !each(words) { return }
    }
}

/// The speaker's prompt (`src/speaker.rs`), at one moment of the work.
func prompt(_ said: String) -> String {
    """
    You speak with a person while a worker does a task for them. You cannot do or change anything yourself.

    # The work
    The task: Read every note in notes/ and write its summary to out/.
    Now: Reading ember.txt. Step 9, 34 s.
    Done so far: anchor.txt, bakery.txt, cellar.txt and delta.txt are read and their summaries written.
    Left: ember.txt, ferry.txt, garden.txt, harbour.txt.

    # The person says now
    \(said)

    # Your answer
    Write one line: the word answer, pass or stop, a colon, and what you say to them in at most 25 words.
    - answer: you can tell from The work, or nothing has to be done. Say only what is written there.
    - pass: they want something changed, added or left out, or ask what The work does not say. The worker gets their words. Say in short that you tell the worker; it is not done yet.
    - stop: they plainly want all of the work ended now.
    For example:
    answer: Two of the five pages are translated; the third is being read.
    pass: I'll tell the worker to leave out the last page.
    stop: Stopping the work now.
    """
}

/// The first part that can be spoken: to the end of a sentence, or a comma after a few words.
func speakable(_ answer: String) -> String? {
    guard let colon = answer.firstIndex(of: ":") else { return nil }
    let words = Array(answer[answer.index(after: colon)...])
    for (n, letter) in words.enumerated() {
        let isEnd = ".?!".contains(letter) || (n > 12 && ",;—".contains(letter))
        // A stop inside delta.txt is no end: a space must follow.
        if isEnd, n + 1 < words.count, words[n + 1].isWhitespace { return String(words[...n]).trimmingCharacters(in: .whitespaces) }
    }
    return nil
}

@main struct Main {
    static func main() async throws {
        let given = Array(CommandLine.arguments.dropFirst(2))
        switch CommandLine.arguments.dropFirst().first {
        case "hear": for path in given { tell("— \(path)"); _ = try await hear(path, quick: 300, slow: 1000, log: true) }
        case "ends": try await ends(given)
        case "speak": await speak(given)
        case "turn": try await turns(given.filter { !$0.hasPrefix("voice=") }, given.first { $0.hasPrefix("voice=") }.map { String($0.dropFirst(6)) } ?? "Samantha")
        case "barge": try await barge(given[0])
        default: tell("voice hear|ends|speak|turn|barge …")
        }
    }

    static func ends(_ paths: [String]) async throws {
        for (quick, slow, settles) in [(300.0, 300.0, true), (700, 700, true), (1000, 1000, false), (300, 1000, true), (300, 1000, false), (500, 1000, true)] {
            var waits: [Double] = [], cutIn = 0
            for path in paths {
                let turn = try await hear(path, quick: quick, slow: slow, settles: settles, log: false)
                waits.append(turn.ended - turn.lastLoud)
                cutIn += turn.cutIns.isEmpty ? 0 : 1
            }
            waits.sort()
            tell(String(format: "sentence %4.0f ms, else %4.0f ms, %@: ends %4.0f ms after the last sound (median), %4.0f at most; cuts in on %d of %d", quick, slow, settles ? "settled at the pause" : "as it comes", waits[waits.count / 2], waits.last!, cutIn, paths.count))
        }
    }

    static func speak(_ names: [String]) async {
        let voice = Voice()
        for name in names {
            for time in 1...4 {
                let made = await voice.make("Three of eight are done, and I am reading the fourth now.", voiceNamed(name))
                tell(String(format: "%@ #%d: first sound %.0f ms, all %.0f ms for %.1f s of speech", voiceNamed(name)?.name ?? "none", time, made.first, made.all, made.seconds))
            }
        }
    }

    static func turns(_ paths: [String], _ name: String) async throws {
        let voice = Voice()
        _ = await voice.make("Ready.", voiceNamed(name))
        var totals: [Double] = []
        for path in paths {
            let turn = try await hear(path, quick: 300, slow: 1000, log: false)
            // hear() also lets the text settle; a real turn goes on at once with the words it has.
            let asked = now()
            var answer = "", first: Double?, part: String?
            try await ask(prompt(turn.atEnd)) { more in
                if first == nil { first = now() }
                answer += more
                part = speakable(answer)
                return part == nil
            }
            let ready = now()
            let words = part ?? answer.split(separator: ":", maxSplits: 1).last.map(String.init) ?? answer
            let sound = await voice.make(words, voiceNamed(name))
            let total = (turn.ended - turn.lastLoud) + (ready - asked) + sound.first
            totals.append(total)
            tell(String(format: "turn ends %4.0f + first word %4.0f + rest of the phrase %4.0f + voice %4.0f = %4.0f ms | “%@” → “%@”", turn.ended - turn.lastLoud, (first ?? ready) - asked, ready - (first ?? ready), sound.first, total, turn.atEnd, words))
        }
        totals.sort()
        tell(String(format: "end of speech to first sound: median %.0f ms, %.0f–%.0f, %d turns, voice %@", totals[totals.count / 2], totals.first!, totals.last!, totals.count, name))
    }

    /// The voice is being heard (a clock takes its buffers as a loudspeaker would). A person begins
    /// after 1.5 s. How long until the voice is silent, and which words were heard by then.
    static func barge(_ path: String) async throws {
        let words = "Four of the eight notes are done. I am reading the fifth, which tells of a fire that was kept alive for forty days, and after it come the ferry, the garden and the harbour."
        let voice = Voice()
        let made = await voice.make(words, voiceNamed("Samantha"))
        let (own, marks, voiceRate) = (made.sound, made.marks, made.rate)
        let person = try samples(path)
        let onset = person.firstIndex { abs($0) > 0.02 } ?? 0
        // The mark's place is in bytes or in samples, by the voice; the last one tells which.
        let scale = (marks.last?.0 ?? 0) > Double(own.count) ? 4.0 : 1
        for needed in [1, 3, 6] {
            let starts = now() + 1500
            var loudFrames = 0, at = 0, stopped = 0.0
            while stopped == 0, at + frame < person.count {
                let due = starts + Double(at + frame) / rate * 1000
                try await Task.sleep(nanoseconds: UInt64(max(0, due - now()) * 1e6))
                loudFrames = isLoud(person[at..<at + frame]) ? loudFrames + 1 : 0
                if loudFrames >= needed { stopped = now() }
                at += frame
            }
            let played = (stopped - (starts - 1500)) / 1000 * voiceRate
            let last = marks.last { $0.0 / scale <= played }
            let said = last.map { (words as NSString).substring(to: $0.1.location + $0.1.length) } ?? "(no marks)"
            tell(String(format: "%d loud frames needed: silent %.0f ms after the person began; heard by then: “%@”", needed, stopped - (starts + Double(onset) / rate * 1000), said))
        }
        // Without echo cancelling the ear hears the voice itself.
        let step = Int(voiceRate / 50)
        let loud = stride(from: 0, to: own.count - step, by: step).filter { isLoud(ArraySlice(own[$0..<$0 + step].map { $0 * 0.1 })) }.count
        tell("the voice itself back at the ear, 20 dB softer: loud in \(loud) of \(own.count / step) frames, so it would interrupt itself")
    }
}
