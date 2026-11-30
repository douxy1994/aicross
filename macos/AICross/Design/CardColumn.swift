import CoreGraphics

/// Horizontal edges only: vertical scrolling must never move or invalidate the toolbar.
struct CardColumn: Equatable {
    let minX: CGFloat
    let maxX: CGFloat
    var width: CGFloat { maxX - minX }

    init(_ frame: CGRect) {
        minX = frame.minX
        maxX = frame.maxX
    }

    static func insets(shellWidth: CGFloat, measured: Self?) -> (leading: CGFloat, trailing: CGFloat) {
        guard let column = measured, column.width > 0,
              column.minX >= 0, column.maxX <= shellWidth else { return (28, 28) }
        return (column.minX, shellWidth - column.maxX)
    }
}
