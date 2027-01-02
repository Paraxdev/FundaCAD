import XCTest

/// Plays the lines of the file STEPS in the installed app and writes its pictures to the folder SHOTS. Places are points.
final class Touch: XCTestCase {
    func testSteps() throws {
        continueAfterFailure = false
        let env = ProcessInfo.processInfo.environment
        let steps = try String(contentsOfFile: env["STEPS"]!, encoding: .utf8)
        let app = XCUIApplication(bundleIdentifier: "dev.fundacad.Experimental")
        // touch.sh has started it, the test's own launch gives up on a slow machine.
        app.activate()
        for line in steps.split(separator: "\n") where !line.hasPrefix("#") {
            print("step \(line)")
            try step(line.split(separator: " ").map(String.init), app, env["SHOTS"]!)
            XCTAssertEqual(app.state, .runningForeground, "the app ended after: \(line)")
        }
    }

    private func step(_ words: [String], _ app: XCUIApplication, _ shots: String) throws {
        func at(_ i: Int) -> XCUICoordinate {
            let place = CGVector(dx: Double(words[i])!, dy: Double(words[i + 1])!)
            return app.coordinate(withNormalizedOffset: .zero).withOffset(place)
        }
        switch words[0] {
        case "wait": Thread.sleep(forTimeInterval: Double(words[1])!)
        case "tap": at(1).tap()
        case "hold": at(1).press(forDuration: 1)
        case "drag": at(1).press(forDuration: 0.05, thenDragTo: at(3))
        case "pinch": app.windows.firstMatch.pinch(withScale: Double(words[1])!, velocity: Double(words[1])! > 1 ? 1 : -1)
        case "type": app.typeText(words.dropFirst().joined(separator: " "))
        // The file picker is another program's view and can take a minute to show on a slow machine.
        case "find":
            let name = words.dropFirst().joined(separator: " ")
            let found = app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH[c] %@", name))
            XCTAssertTrue(found.firstMatch.waitForExistence(timeout: 90), "no \(name) in sight")
            found.allElementsBoundByIndex.last(where: \.isHittable)?.tap()
        case "button": app.buttons[words.dropFirst().joined(separator: " ")].firstMatch.tap()
        case "turn": XCUIDevice.shared.orientation = words[1] == "left" ? .landscapeLeft : .portrait
        case "shot":
            let picture = XCUIScreen.main.screenshot().pngRepresentation
            try picture.write(to: URL(fileURLWithPath: "\(shots)/\(words[1]).png"))
        case "tree": try app.debugDescription.write(toFile: "\(shots)/\(words[1]).txt", atomically: true, encoding: .utf8)
        default: XCTFail("no such step: \(words[0])")
        }
    }
}
