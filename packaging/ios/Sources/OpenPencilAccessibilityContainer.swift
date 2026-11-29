import Foundation
import UIKit

/// Decoded surface-logical accessibility bounds emitted by
/// `op_a11y_tree_snapshot_json`.
struct OpA11yBounds: Decodable, Equatable {
    let x: CGFloat
    let y: CGFloat
    let width: CGFloat
    let height: CGFloat

    var cgRect: CGRect {
        CGRect(x: x, y: y, width: width, height: height)
    }
}

/// Decoded semantic node from `op_a11y_tree_snapshot_json`.
struct OpA11ySnapshotNode: Decodable, Equatable {
    let id: String
    let parentId: String?
    let role: String
    let label: String
    let value: String?
    let bounds: OpA11yBounds
    let focused: Bool
    let selected: Bool
    let enabled: Bool
    let actions: [String]
    let children: [String]

    enum CodingKeys: String, CodingKey {
        case id
        case parentId = "parent_id"
        case role
        case label
        case value
        case bounds
        case focused
        case selected
        case enabled
        case actions
        case children
    }
}

/// Decoded root accessibility tree snapshot from `op_a11y_tree_snapshot_json`.
struct OpA11yTreeSnapshot: Decodable {
    let rootId: String
    let focusedId: String?
    let nodes: [OpA11ySnapshotNode]

    enum CodingKeys: String, CodingKey {
        case rootId = "root_id"
        case focusedId = "focused_id"
        case nodes
    }
}

/// VoiceOver `UIAccessibilityElement` proxy for a single OpenPencil canvas node.
final class OpenPencilAccessibilityElement: UIAccessibilityElement {
    let nodeId: String
    private weak var container: OpenPencilAccessibilityContainer?
    private let logicalBounds: CGRect

    init(
        accessibilityContainer container: OpenPencilAccessibilityContainer,
        node: OpA11ySnapshotNode
    ) {
        self.nodeId = node.id
        self.container = container
        self.logicalBounds = node.bounds.cgRect
        super.init(accessibilityContainer: container.hostView as Any)
        self.accessibilityIdentifier = node.id
        self.accessibilityLabel = node.label
        self.accessibilityValue = node.value
        self.accessibilityTraits = Self.traits(for: node)
        self.isAccessibilityElement = true
    }

    override var accessibilityFrame: CGRect {
        get {
            guard let view = container?.hostView else { return .zero }
            return UIAccessibility.convertToScreenCoordinates(logicalBounds, in: view)
        }
        set {}
    }

    override func accessibilityActivate() -> Bool {
        container?.performAction(.click, nodeId: nodeId, value: nil) ?? false
    }

    override func accessibilityIncrement() {
        _ = container?.performAction(.increment, nodeId: nodeId, value: nil)
    }

    override func accessibilityDecrement() {
        _ = container?.performAction(.decrement, nodeId: nodeId, value: nil)
    }

    override func accessibilityElementDidBecomeFocused() {
        _ = container?.performAction(.focus, nodeId: nodeId, value: nil)
    }

    override func accessibilityPerformEscape() -> Bool {
        container?.performAction(.dismiss, nodeId: nodeId, value: nil) ?? false
    }

    private static func traits(for node: OpA11ySnapshotNode) -> UIAccessibilityTraits {
        var traits: UIAccessibilityTraits = []
        switch node.role {
        case "text":
            traits.insert(.staticText)
            if node.actions.contains("increment") {
                traits.insert(.adjustable)
            }
        case "image":
            traits.insert(.image)
        case "button":
            traits.insert(.button)
        default:
            break
        }
        if node.selected {
            traits.insert(.selected)
        }
        if !node.enabled {
            traits.insert(.notEnabled)
        }
        return traits
    }
}

/// Canonical `OpA11yActionKind` bridge mirroring `include/op_engine.h`.
enum OpA11yAction: Int32 {
    case focus = 0
    case click = 1
    case increment = 2
    case decrement = 3
    case setValue = 4
    case scrollIntoView = 5
    case dismiss = 6
}

/// Bridges the live `OpEngineHost` accessibility tree to UIKit VoiceOver
/// (`UIAccessibilityContainer`) via `op_a11y_tree_snapshot_json`,
/// `op_a11y_hit_test`, `op_a11y_perform_action`, and `op_a11y_set_preferences`.
final class OpenPencilAccessibilityContainer: NSObject {
    weak var hostView: UIView?
    weak var engineHost: OpEngineHost?
    private var cachedElements: [OpenPencilAccessibilityElement] = []

    init(hostView: UIView, engineHost: OpEngineHost) {
        self.hostView = hostView
        self.engineHost = engineHost
        super.init()
    }

    /// Synchronize iOS Dynamic Type, Reduce Motion, and Increase Contrast
    /// preferences into the Rust engine session.
    func syncSystemPreferences() {
        precondition(Thread.isMainThread)
        guard let engine = engineHost?.engine else { return }
        let reducedMotion = UIAccessibility.isReduceMotionEnabled
        let highContrast = UIAccessibility.isDarkerSystemColorsEnabled
        let textScale = Float(UIFontMetrics.default.scaledValue(for: 16.0) / 16.0)
        _ = op_a11y_set_preferences(engine, reducedMotion, highContrast, max(textScale, 0.5))
    }

    /// Rebuild cached `UIAccessibilityElement` proxies from `op_a11y_tree_snapshot_json`.
    @discardableResult
    func refreshAccessibilityElements() -> [OpenPencilAccessibilityElement] {
        precondition(Thread.isMainThread)
        guard let snapshot = fetchSnapshot() else {
            cachedElements = []
            return []
        }
        cachedElements = snapshot.nodes
            .filter { $0.id != snapshot.rootId && $0.bounds.width > 0 && $0.bounds.height > 0 }
            .map { OpenPencilAccessibilityElement(accessibilityContainer: self, node: $0) }
        return cachedElements
    }

    /// Expose refreshed elements for `UIView.accessibilityElements`.
    override var accessibilityElements: [Any]? {
        get { refreshAccessibilityElements() }
        set {}
    }

    /// Hit-test a surface-logical point via `op_a11y_hit_test` for Explore-by-Touch.
    func hitTestElement(at logicalPoint: CGPoint) -> OpenPencilAccessibilityElement? {
        precondition(Thread.isMainThread)
        guard let nodeId = hitTestNodeId(at: logicalPoint) else { return nil }
        if cachedElements.isEmpty {
            refreshAccessibilityElements()
        }
        return cachedElements.first { $0.nodeId == nodeId }
    }

    /// Dispatch a canonical `OpA11yAction` into `op_a11y_perform_action`.
    @discardableResult
    func performAction(_ action: OpA11yAction, nodeId: String, value: String?) -> Bool {
        precondition(Thread.isMainThread)
        guard let engine = engineHost?.engine else { return false }
        let nodeData = Data(nodeId.utf8)
        let valueData = Data((value ?? "").utf8)
        let status = nodeData.withUnsafeBytes { nodeBuf in
            valueData.withUnsafeBytes { valueBuf in
                op_a11y_perform_action(
                    engine,
                    action.rawValue,
                    nodeBuf.bindMemory(to: UInt8.self).baseAddress,
                    nodeData.count,
                    valueBuf.bindMemory(to: UInt8.self).baseAddress,
                    valueData.count
                )
            }
        }
        if status == OpStatus_Ok {
            UIAccessibility.post(notification: .layoutChanged, argument: nil)
            return true
        }
        return false
    }

    private func fetchSnapshot() -> OpA11yTreeSnapshot? {
        guard let engine = engineHost?.engine else { return nil }
        var required: Int = 0
        guard op_a11y_tree_snapshot_json(engine, nil, 0, &required) == OpStatus_Ok,
              required > 0 else {
            return nil
        }
        var buffer = [UInt8](repeating: 0, count: required)
        var written: Int = 0
        let status = buffer.withUnsafeMutableBufferPointer { ptr in
            op_a11y_tree_snapshot_json(engine, ptr.baseAddress, ptr.count, &written)
        }
        guard status == OpStatus_Ok, written > 0 else { return nil }
        let data = Data(buffer.prefix(written))
        return try? JSONDecoder().decode(OpA11yTreeSnapshot.self, from: data)
    }

    private func hitTestNodeId(at logicalPoint: CGPoint) -> String? {
        guard let engine = engineHost?.engine else { return nil }
        var required: Int = 0
        guard op_a11y_hit_test(engine, Float(logicalPoint.x), Float(logicalPoint.y), nil, 0, &required) == OpStatus_Ok,
              required > 0 else {
            return nil
        }
        var buffer = [UInt8](repeating: 0, count: required)
        var written: Int = 0
        let status = buffer.withUnsafeMutableBufferPointer { ptr in
            op_a11y_hit_test(
                engine,
                Float(logicalPoint.x),
                Float(logicalPoint.y),
                ptr.baseAddress,
                ptr.count,
                &written
            )
        }
        guard status == OpStatus_Ok, written > 0 else { return nil }
        return String(bytes: buffer.prefix(written), encoding: .utf8)
    }
}

private var opA11yContainerKey: UInt8 = 0

extension OpPlayerView {
    /// Lazily attached VoiceOver accessibility bridge for this surface view.
    var openPencilAccessibilityContainer: OpenPencilAccessibilityContainer {
        if let existing = objc_getAssociatedObject(self, &opA11yContainerKey)
            as? OpenPencilAccessibilityContainer
        {
            return existing
        }
        let created = OpenPencilAccessibilityContainer(hostView: self, engineHost: host)
        objc_setAssociatedObject(
            self,
            &opA11yContainerKey,
            created,
            .OBJC_ASSOCIATION_RETAIN_NONATOMIC
        )
        return created
    }

    /// Expose the live canvas semantic tree to UIKit VoiceOver.
    @objc override var accessibilityElements: [Any]? {
        get {
            openPencilAccessibilityContainer.syncSystemPreferences()
            return openPencilAccessibilityContainer.refreshAccessibilityElements()
        }
        set {}
    }
}
