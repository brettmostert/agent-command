import AppKit

/// A split view whose divider is a thin line in the theme's colors.
final class ThemedSplitView: NSSplitView {
    override var dividerColor: NSColor { AppTheme.shared.line }
    override var dividerThickness: CGFloat { 1 }
    // The thin style has no grab handle drawn on the line.
    override var dividerStyle: NSSplitView.DividerStyle {
        get { .thin }
        set {}
    }

    /// Called once you've dragged the divider.
    var onDragged: (() -> Void)?

    override func mouseDown(with event: NSEvent) {
        super.mouseDown(with: event) // until the button is up
        onDragged?()
    }

    /// Starts the line under the title bar, where it would cross the window's buttons.
    var clearsTitleBar = false {
        didSet { needsDisplay = true }
    }

    override func drawDivider(in rect: NSRect) {
        var line = rect
        if clearsTitleBar, let window {
            line = rect.intersection(convert(window.contentLayoutRect, from: nil))
        }
        super.drawDivider(in: line)
    }
}
