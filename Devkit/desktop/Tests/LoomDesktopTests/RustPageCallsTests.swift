#if DEBUG && (os(Linux) || os(Windows))
@testable import LoomRenderer
import LoomCore
import XCTest

class RustPageTestCase: DesktopTextTestCase {
    let window = TestRenderWindow()

    func play(_ source: String, inRust: Bool, _ steps: [(Screen) throws -> Void], step: Double = 1.0 / 60, density: Double = 1, prepare: (Screen) -> Void = { _ in }, staysInRust: Bool = true, look: @escaping (Screen) -> Void) throws -> Data {
        let (wasOn, now) = (RustHostedPage.isOn, RustHostedPage.now)
        var failure: Error?, clock = 0.0
        (RustHostedPage.isOn, RustHostedPage.now) = (inRust, { clock })
        defer { (RustHostedPage.isOn, RustHostedPage.now) = (wasOn, now) }
        let screen = try make(source, held: true)
        prepare(screen)
        let picture = try captureData(size, density, frame: { [unowned self] scale in
            clock += step
            window.wake = nil
            window.perform { screen.frame(size, scale: scale, time: clock) }
            if staysInRust { XCTAssertEqual(screen.drawsRustPage, inRust) }
        }) { index in
            look(screen)
            guard index < steps.count else { return false }
            do { try steps[index](screen) } catch { failure = error }
            return failure == nil
        }
        if let failure { throw failure }
        return picture
    }
}

final class RustPageCallsTests: RustPageTestCase {
    private func told(by source: String, inRust: Bool, _ steps: [(Screen) throws -> Void]) throws -> (calls: [[String]], picture: Data) {
        var calls: [[String]] = []
        let picture = try play(source, inRust: inRust, steps) { [unowned self] _ in calls.append(take()) }
        return (calls, picture)
    }

    private func compare(_ source: String, _ expected: [[String]], line: UInt = #line, _ steps: ((Screen) throws -> Void)...) throws {
        let swift = try told(by: source, inRust: false, steps), rust = try told(by: source, inRust: true, steps)
        XCTAssertEqual(swift.calls, expected, "Swift", line: line)
        XCTAssertEqual(rust.calls, expected, "Rust", line: line)
        XCTAssertEqual(rust.picture, swift.picture, line: line)
    }

    func testAPageDrawnByRustStandsOnThePixelsOfItsZoomedWindow() throws {
        let page = """
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) { for color in ["#ff0000", "#00ff00", "#0000ff", "#ffff00", "#00ffff"] key color { Rect().fill(color).fillWidth() } }.frame(width: 204, height: 41)
            Spacer()
        }.fillWidth().fillHeight()
        """
        let zooms: [(Screen) throws -> Void] = [1, 1.25].map { zoom in { [unowned self] _ in window.interfaceScale = zoom } }
        let pictures = try [false, true].map { inRust in
            window.interfaceScale = 1.25
            return try play(page, inRust: inRust, zooms, density: 1.25) { _ in }
        }
        XCTAssertEqual(pictures[1], pictures[0])
    }

    func testAPageDrawnByRustTellsOfEveryViewThatComesAndGoes() throws {
        let page = """
        state open = false
        state rows = ["a", "b"]
        VStack(alignment: .leading, spacing: 0) {
            Rect().fill(.red).frame(width: 40, height: 20).onAppear { emit("in", "top") }
            for row in rows key row { Rect().fill(.blue).frame(width: 60, height: 20).onAppear { emit("in", row) }.onDisappear { emit("out", row) } }
            if open { VStack { Rect().fill(.green).frame(width: 80, height: 20).onAppear { emit("in", "inner") } }.onAppear { emit("in", "panel") }.onDisappear { emit("out", "panel") } }
            Spacer()
        }.fillWidth().fillHeight()
        """
        try compare(page, [["in top", "in a", "in b"], [], ["in panel", "in inner"], ["out a", "in c"], ["out c", "out b", "out panel"]],
                    { _ in },
                    { $0.show(["open": .bool(true)]) },
                    { $0.show(["rows": .list([.string("c"), .string("b")])]) },
                    { $0.show(["rows": .list([]), "open": .bool(false)]) })
    }

    func testAPageDrawnByRustTellsOfEveryChangeOnceAndInOrder() throws {
        let page = """
        state count = 0
        state double = 0
        VStack(alignment: .leading, spacing: 0) {
            Rect().fill(.red).frame(width: 40 + count * 10, height: 20).onTap { count += 1 }.onChange(of: count) { emit("count", oldValue, newValue); double = newValue * 2 }
            Text("\\(double)").frame(height: 20).onChange(of: double) { emit("double", oldValue, newValue) }
            Rect().fill(.blue).frame(width: 40, height: 20).onTap { count = 0; emit("cleared") }
            Spacer()
        }.fillWidth().fillHeight()
        """
        let add = CGPoint(x: 10, y: 10), clear = CGPoint(x: 10, y: 50)
        try compare(page, [[], ["count 0 1", "double 0 2"], ["count 1 3", "double 2 6"], ["cleared", "count 3 0", "double 6 0"], ["cleared"], ["count 0 7", "double 0 14"]],
                    { $0.click(add) },
                    { $0.click(add); $0.click(add) },
                    { $0.click(clear) },
                    { $0.click(add); $0.click(clear) },
                    { $0.show(["count": .int(7)]) })
    }

    func testAPageDrawnByRustWakesTheWindowForAnActionThatWaits() throws {
        let page = "ZStack { Rect().fill(.red).frame(width: 40, height: 20).onAppear { after(0.02) { emit(\"later\") } } }"
        for inRust in [false, true] {
            var calls: [[String]] = [], wakes: [Double?] = []
            _ = try play(page, inRust: inRust, [{ _ in }, { _ in }, { _ in }]) { [unowned self] _ in
                calls.append(take())
                wakes.append(window.wake.map { ($0 * 1_000).rounded() })
            }
            XCTAssertEqual(calls, [[], [], ["later"], []])
            XCTAssertEqual(wakes, [20, 3, nil, nil])
        }
    }

    func testAPageDrawnByRustTellsWhereAViewLies() throws {
        let page = """
        state wide = 40
        state box = null
        state shown = true
        VStack(alignment: .leading, spacing: 0) {
            if shown { Rect().fill(.blue).frame(width: 20, height: 30) }
            Rect().fill(.red).frame(width: wide, height: 20).onTap { wide += 15 }.geometry($box).onChange { emit("box", newValue.width, newValue.rootY) }
            Text("\\(box?.width ?? 0)")
            Spacer()
        }.fillWidth().fillHeight()
        """
        try compare(page, [["box 40 30"], ["box 55 30"], ["box 55 0"], []],
                    { $0.click(CGPoint(x: 10, y: 40)) },
                    { $0.show(["shown": .bool(false)]) },
                    { $0.show(["shown": .bool(false)]) })
    }

    func testAPressOnAViewThatBecomesBusyEndsOnAPageDrawnByRust() throws {
        let page = """
        state waits = false
        VStack(alignment: .leading, spacing: 0) {
            Rect().fill(.red).frame(width: 40, height: 20).onTap { emit("sent") }.busy(waits)
            Button { Rect().fill(.blue).frame(width: 40, height: 20) }.onTap { emit("pressed") }.busy(waits)
            Spacer()
        }.fillWidth().fillHeight()
        """
        let send = CGPoint(x: 10, y: 10), press = CGPoint(x: 10, y: 30)
        try compare(page, [[], ["sent", "pressed"], [], [], [], ["sent", "pressed"]],
                    { $0.click(send); $0.click(press) },
                    { $0.down(press, button: 0, clicks: 1, modifiers: 0); $0.show(["waits": .bool(true)]) },
                    { XCTAssertNil($0.painter.pressed); $0.up(press, button: 0, clicks: 1, modifiers: 0) },
                    { $0.click(send); $0.click(press); $0.show(["waits": .bool(false)]) },
                    { $0.click(send); $0.click(press) })
    }
}
#endif
