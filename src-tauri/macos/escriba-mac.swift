// escriba-mac: o ajudante nativo do Escriba no macOS (vai dentro do .app, ao
// lado do executável principal). O Rust chama ele para o que só as APIs da
// Apple fazem bem:
//
//   escriba-mac snapshot   → JSON numa linha: quem usa o microfone agora, os
//                            apps abertos e os títulos das janelas.
//   escriba-mac capture    → o som do Mac (os outros da chamada), via "process
//                            tap" do Core Audio (macOS 14.2+). Escreve na saída
//                            padrão: 4 bytes com a taxa (u32 LE) e depois amostras
//                            mono f32 LE, até a entrada padrão fechar.
//
// Nada de áudio é guardado aqui: o Rust lê, reamostra e grava a faixa.

import AppKit
import CoreAudio
import CoreGraphics
import Foundation

// MARK: - Utilidades

func fail(_ msg: String) -> Never {
    FileHandle.standardError.write(("escriba-mac: " + msg + "\n").data(using: .utf8)!)
    exit(1)
}

func address(_ selector: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress(mSelector: selector, mScope: scope, mElement: kAudioObjectPropertyElementMain)
}

func readU32(_ obj: AudioObjectID, _ selector: AudioObjectPropertySelector) -> UInt32? {
    var addr = address(selector)
    var value: UInt32 = 0
    var size = UInt32(MemoryLayout<UInt32>.size)
    return AudioObjectGetPropertyData(obj, &addr, 0, nil, &size, &value) == noErr ? value : nil
}

func readString(_ obj: AudioObjectID, _ selector: AudioObjectPropertySelector) -> String? {
    var addr = address(selector)
    var value: Unmanaged<CFString>?
    var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
    guard AudioObjectGetPropertyData(obj, &addr, 0, nil, &size, &value) == noErr, let v = value else { return nil }
    return v.takeRetainedValue() as String
}

func readObjects(_ obj: AudioObjectID, _ selector: AudioObjectPropertySelector) -> [AudioObjectID] {
    var addr = address(selector)
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(obj, &addr, 0, nil, &size) == noErr, size > 0 else { return [] }
    var list = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
    guard AudioObjectGetPropertyData(obj, &addr, 0, nil, &size, &list) == noErr else { return [] }
    return list
}

// MARK: - snapshot

/// O bundle id de um processo (ou do app que o contém, para os "helpers").
func bundleID(pid: pid_t) -> String? {
    if let app = NSRunningApplication(processIdentifier: pid), let id = app.bundleIdentifier {
        return id
    }
    return nil
}

/// Quem está capturando do microfone agora (Core Audio, macOS 14+).
func micUsers() -> [String] {
    var out: [String] = []
    let own = getppid()
    for p in readObjects(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyProcessObjectList) {
        guard readU32(p, kAudioProcessPropertyIsRunningInput) == 1 else { continue }
        var pid: pid_t = 0
        var addr = address(kAudioProcessPropertyPID)
        var size = UInt32(MemoryLayout<pid_t>.size)
        _ = AudioObjectGetPropertyData(p, &addr, 0, nil, &size, &pid)
        if pid == own || pid == getpid() { continue }
        let id = readString(p, kAudioProcessPropertyBundleID).flatMap { $0.isEmpty ? nil : $0 } ?? bundleID(pid: pid) ?? ""
        if !id.isEmpty && !out.contains(id) { out.append(id) }
    }
    return out
}

func runningApps() -> [String] {
    var out: [String] = []
    for app in NSWorkspace.shared.runningApplications {
        if let id = app.bundleIdentifier, !out.contains(id) { out.append(id) }
    }
    return out
}

/// Títulos das janelas comuns. O CGWindowList só dá o título com a permissão de
/// Gravação de Tela; sem ela, tenta pela Acessibilidade (se o app tiver).
func windows() -> [[String: String]] {
    var out: [[String: String]] = []
    var pids: [pid_t: String] = [:]
    let info = CGWindowListCopyWindowInfo([.optionAll, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    for w in info {
        guard (w[kCGWindowLayer as String] as? Int) == 0,
              let pid = w[kCGWindowOwnerPID as String] as? pid_t else { continue }
        let title = (w[kCGWindowName as String] as? String) ?? ""
        let id = pids[pid] ?? bundleID(pid: pid) ?? ""
        pids[pid] = id
        if !title.isEmpty && !id.isEmpty {
            out.append(["app": id, "title": title])
        }
    }
    if out.isEmpty && AXIsProcessTrusted() {
        for app in NSWorkspace.shared.runningApplications where app.activationPolicy == .regular {
            guard let id = app.bundleIdentifier else { continue }
            let el = AXUIElementCreateApplication(app.processIdentifier)
            var value: CFTypeRef?
            guard AXUIElementCopyAttributeValue(el, kAXWindowsAttribute as CFString, &value) == .success,
                  let wins = value as? [AXUIElement] else { continue }
            for win in wins {
                var t: CFTypeRef?
                if AXUIElementCopyAttributeValue(win, kAXTitleAttribute as CFString, &t) == .success, let s = t as? String, !s.isEmpty {
                    out.append(["app": id, "title": s])
                }
            }
        }
    }
    return out
}

func snapshot() {
    let mic = micUsers()
    // Sem ninguém no microfone não há reunião: nem lê o resto.
    let obj: [String: Any] = mic.isEmpty
        ? ["mic": mic, "running": [String](), "windows": [[String: String]]()]
        : ["mic": mic, "running": runningApps(), "windows": windows()]
    let data = try! JSONSerialization.data(withJSONObject: obj)
    FileHandle.standardOutput.write(data)
    FileHandle.standardOutput.write("\n".data(using: .utf8)!)
}

// MARK: - capture

final class Tap {
    var tapID = AudioObjectID(kAudioObjectUnknown)
    var aggID = AudioObjectID(kAudioObjectUnknown)
    var procID: AudioDeviceIOProcID?
    let queue = DispatchQueue(label: "escriba.tap")
    let out = FileHandle.standardOutput

    func start() {
        guard #available(macOS 14.2, *) else { fail("o som do Mac precisa do macOS 14.2 ou mais novo") }
        let desc = CATapDescription(monoGlobalTapButExcludeProcesses: [])
        desc.uuid = UUID()
        desc.name = "Escriba"
        desc.isPrivate = true
        desc.muteBehavior = .unmuted
        var err = AudioHardwareCreateProcessTap(desc, &tapID)
        guard err == noErr else { fail("não consegui criar o tap de áudio (\(err))") }

        // O tap só entrega áudio dentro de um "aggregate device" privado.
        var outDev = AudioObjectID(kAudioObjectUnknown)
        var addr = address(kAudioHardwarePropertyDefaultSystemOutputDevice)
        var size = UInt32(MemoryLayout<AudioObjectID>.size)
        AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size, &outDev)
        guard let outUID = readString(outDev, kAudioDevicePropertyDeviceUID) else { fail("sem saída de áudio") }
        let agg: [String: Any] = [
            kAudioAggregateDeviceNameKey: "Escriba",
            kAudioAggregateDeviceUIDKey: UUID().uuidString,
            kAudioAggregateDeviceMainSubDeviceKey: outUID,
            kAudioAggregateDeviceIsPrivateKey: true,
            kAudioAggregateDeviceIsStackedKey: false,
            kAudioAggregateDeviceTapAutoStartKey: true,
            kAudioAggregateDeviceSubDeviceListKey: [[kAudioSubDeviceUIDKey: outUID]],
            kAudioAggregateDeviceTapListKey: [[kAudioSubTapDriftCompensationKey: true, kAudioSubTapUIDKey: desc.uuid.uuidString]],
        ]
        err = AudioHardwareCreateAggregateDevice(agg as CFDictionary, &aggID)
        guard err == noErr else { fail("não consegui criar o dispositivo de captura (\(err))") }

        var fmt = AudioStreamBasicDescription()
        var faddr = address(kAudioTapPropertyFormat)
        var fsize = UInt32(MemoryLayout<AudioStreamBasicDescription>.size)
        err = AudioObjectGetPropertyData(tapID, &faddr, 0, nil, &fsize, &fmt)
        guard err == noErr, fmt.mFormatID == kAudioFormatLinearPCM, fmt.mFormatFlags & kAudioFormatFlagIsFloat != 0, fmt.mBitsPerChannel == 32 else {
            fail("formato do tap inesperado (\(err))")
        }
        var rate = UInt32(fmt.mSampleRate.rounded()).littleEndian
        out.write(Data(bytes: &rate, count: 4))
        let interleaved = fmt.mFormatFlags & kAudioFormatFlagIsNonInterleaved == 0
        let channels = Int(max(fmt.mChannelsPerFrame, 1))

        err = AudioDeviceCreateIOProcIDWithBlock(&procID, aggID, queue) { [out] _, input, _, _, _ in
            let list = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input))
            guard let first = list.first, let base = first.mData else { return }
            var mono: [Float]
            if interleaved {
                let n = Int(first.mDataByteSize) / 4 / channels
                let p = base.assumingMemoryBound(to: Float.self)
                mono = (0 ..< n).map { i in (0 ..< channels).reduce(0) { $0 + p[i * channels + $1] } / Float(channels) }
            } else {
                let n = Int(first.mDataByteSize) / 4
                mono = [Float](repeating: 0, count: n)
                for b in list {
                    guard let d = b.mData else { continue }
                    let p = d.assumingMemoryBound(to: Float.self)
                    for i in 0 ..< min(n, Int(b.mDataByteSize) / 4) { mono[i] += p[i] }
                }
                if list.count > 1 { for i in 0 ..< n { mono[i] /= Float(list.count) } }
            }
            mono.withUnsafeBytes { out.write(Data($0)) }
        }
        guard err == noErr, let procID else { fail("não consegui abrir o fluxo (\(err))") }
        err = AudioDeviceStart(aggID, procID)
        guard err == noErr else { fail("não consegui começar a captura (\(err))") }
    }

    func stop() {
        if let procID {
            AudioDeviceStop(aggID, procID)
            AudioDeviceDestroyIOProcID(aggID, procID)
        }
        if aggID != kAudioObjectUnknown { AudioHardwareDestroyAggregateDevice(aggID) }
        if #available(macOS 14.2, *), tapID != kAudioObjectUnknown { AudioHardwareDestroyProcessTap(tapID) }
    }
}

func capture() {
    // O Escriba fecha a saída quando para de ler: sai quieto em vez de morrer com SIGPIPE.
    signal(SIGPIPE, SIG_IGN)
    let tap = Tap()
    tap.start()
    let done = { tap.stop(); exit(0) }
    for sig in [SIGTERM, SIGINT] {
        signal(sig, SIG_IGN)
        let src = DispatchSource.makeSignalSource(signal: sig, queue: .main)
        src.setEventHandler(handler: done)
        src.resume()
        _ = Unmanaged.passRetained(src)
    }
    // Quando a entrada padrão fecha (o Escriba parou ou caiu), encerra.
    DispatchQueue.global().async {
        while (try? FileHandle.standardInput.read(upToCount: 64))?.isEmpty == false {}
        DispatchQueue.main.async(execute: done)
    }
    dispatchMain()
}

// MARK: - main

switch CommandLine.arguments.dropFirst().first {
case "snapshot": snapshot()
case "capture": capture()
default: fail("uso: escriba-mac snapshot | capture")
}
