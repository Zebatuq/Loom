import Foundation
import LoomNavigation
@testable import LoomDesktop
@testable import LoomRenderer

final class TestWindow: LoomRenderWindow {
    let id: UInt32
    var screen: Screen?, stage: DesktopStage?, wake: Double?
    var isOccluded = false, redraws = 0, offers: [String] = [], announcements = Announcements()
    var shown: [Screen] { [screen].compactMap { $0 } }

    init(_ id: UInt32 = 0) { self.id = id }

    func perform<T>(_ work: () throws -> T) rethrows -> T {
        let current = RenderWindows.current
        RenderWindows.current = self
        defer { RenderWindows.current = current }
        return try work()
    }

    func redraw() { redraws += 1 }
    func wake(after seconds: Double) { wake = seconds }
    func retitle(_ title: String) {}
    func dragText(_ text: String) { offers.append(text) }
    func dragFiles(_ paths: [String], from screen: Screen, picture: () -> (FlightPicture, CGRect)?) -> Bool { false }
}

#if LOOM_PORTABLE
final class TestSheet: LoomHostView, PaintedPane {
    var picture: UInt32?
    let cursor: UInt32 = 2
    var text: PaneText?
    var edits: [PaneEdit] = []
    var log: [String] = [], heard: [UInt32] = []
    func edit(_ change: PaneEdit) { edits.append(change) }
    func place(_: CGRect, clip _: CGRect, in _: UInt32) {}
    func unplace() {}
    func takeFocus(step: Int32) { log.append("take \(step)") }
    func focusChanged(_ focused: Bool) { log.append(focused ? "focus" : "blur") }
    func mouse(_ kind: UInt32, at p: CGPoint, button: UInt32, clicks: UInt32, modifiers: UInt32) {
        heard.append(kind)
        log.append("mouse \(kind) \(Int(p.x)),\(Int(p.y))")
    }
    func scroll(at p: CGPoint, dx: Double, dy: Double, modifiers: UInt32) { log.append("scroll \(Int(p.x)),\(Int(p.y)) \(Int(dy))") }
}
#endif
