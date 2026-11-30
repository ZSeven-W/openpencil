package tech.zseven.openpencil

import android.graphics.Rect
import android.os.Bundle
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

/**
 * Android TalkBack `AccessibilityNodeProvider` bridging the Rust engine's
 * live accessibility tree (`OpNative.nativeA11yTreeSnapshot`,
 * `nativeA11yHitTest`, `nativeA11yPerformAction`) into Android virtual views.
 */
class OpenPencilAccessibilityNodeProvider(
    private val hostView: View,
    private val engineProvider: () -> Long,
) : AccessibilityNodeProvider() {

    data class A11yNode(
        val virtualId: Int,
        val id: String,
        val parentId: String?,
        val role: String,
        val label: String,
        val value: String?,
        val left: Float,
        val top: Float,
        val width: Float,
        val height: Float,
        val focused: Boolean,
        val selected: Boolean,
        val enabled: Boolean,
        val actions: List<String>,
        val children: List<String>,
    )

    private var rootId: String = "canvas_root"
    private var focusedNodeId: String? = null
    private var nodesById: Map<String, A11yNode> = emptyMap()
    private var nodesByVirtualId: Map<Int, A11yNode> = emptyMap()

    /** Refresh the cached accessibility snapshot and dispatch incremental TalkBack diff events. */
    fun refreshSnapshot() {
        val engine = engineProvider()
        if (engine == 0L) {
            nodesById = emptyMap()
            nodesByVirtualId = emptyMap()
            focusedNodeId = null
            return
        }
        val raw = OpNative.nativeA11yTreeSnapshot(engine) ?: return
        parseSnapshotJson(raw)
        drainAndDispatchEvents(engine)
    }

    /** Drain granular diff events queued by `AndroidAccessibilityAdapter::apply_tree_update_diff`. */
    fun drainAndDispatchEvents(engineHandle: Long = engineProvider()): Int {
        if (engineHandle == 0L) return 0
        val raw = OpNative.nativeA11yDrainEvents(engineHandle) ?: return 0
        val arr = try {
            JSONArray(raw)
        } catch (_: Exception) {
            return 0
        }
        var dispatched = 0
        for (i in 0 until arr.length()) {
            val item = arr.optJSONObject(i) ?: continue
            val eventType = item.optInt("event_type", 0)
            if (eventType == 0) continue
            val schemaId = item.optString("schema_id", "")
            val virtualViewId = if (schemaId.isNotEmpty() && schemaId != rootId) {
                nodesById[schemaId]?.virtualId ?: HOST_VIEW_ID
            } else {
                HOST_VIEW_ID
            }
            val contentChangeTypes = item.optInt("content_change_types", 0)
            val text = if (item.isNull("text")) null else item.optString("text", "")
            sendVirtualEvent(virtualViewId, eventType, contentChangeTypes, text)
            dispatched += 1
        }
        return dispatched
    }

    /** Parse a JSON snapshot returned by `nativeA11yTreeSnapshot`. */
    internal fun parseSnapshotJson(raw: String) {
        val obj = JSONObject(raw)
        rootId = obj.optString("root_id", "canvas_root")
        focusedNodeId = if (obj.isNull("focused_id")) null else obj.optString("focused_id")
        val arr = obj.optJSONArray("nodes") ?: return
        val byId = LinkedHashMap<String, A11yNode>(arr.length())
        val byVirt = LinkedHashMap<Int, A11yNode>(arr.length())
        for (i in 0 until arr.length()) {
            val n = arr.optJSONObject(i) ?: continue
            val id = n.optString("id")
            if (id.isEmpty()) continue
            val bounds = n.optJSONObject("bounds")
            val actionsArr = n.optJSONArray("actions")
            val actions = mutableListOf<String>()
            if (actionsArr != null) {
                for (a in 0 until actionsArr.length()) {
                    actions.add(actionsArr.optString(a))
                }
            }
            val childrenArr = n.optJSONArray("children")
            val children = mutableListOf<String>()
            if (childrenArr != null) {
                for (c in 0 until childrenArr.length()) {
                    children.add(childrenArr.optString(c))
                }
            }
            val virtualId = if (id == rootId) HOST_VIEW_ID else virtualIdFor(id)
            val node = A11yNode(
                virtualId = virtualId,
                id = id,
                parentId = if (n.isNull("parent_id")) null else n.optString("parent_id"),
                role = n.optString("role", "graphic"),
                label = n.optString("label", id),
                value = if (n.isNull("value")) null else n.optString("value"),
                left = bounds?.optDouble("x", 0.0)?.toFloat() ?: 0f,
                top = bounds?.optDouble("y", 0.0)?.toFloat() ?: 0f,
                width = bounds?.optDouble("width", 0.0)?.toFloat() ?: 0f,
                height = bounds?.optDouble("height", 0.0)?.toFloat() ?: 0f,
                focused = n.optBoolean("focused", false),
                selected = n.optBoolean("selected", false),
                enabled = n.optBoolean("enabled", true),
                actions = actions,
                children = children,
            )
            byId[id] = node
            byVirt[virtualId] = node
        }
        nodesById = byId
        nodesByVirtualId = byVirt
    }

    /** Resolve the virtual view id at surface-logical `(logicalX, logicalY)`. */
    fun virtualViewIdAt(logicalX: Float, logicalY: Float): Int {
        val engine = engineProvider()
        if (engine == 0L) return HOST_VIEW_ID
        val hitId = OpNative.nativeA11yHitTest(engine, logicalX, logicalY) ?: return HOST_VIEW_ID
        if (nodesById.isEmpty()) {
            refreshSnapshot()
        }
        return nodesById[hitId]?.virtualId ?: HOST_VIEW_ID
    }

    override fun createAccessibilityNodeInfo(virtualViewId: Int): AccessibilityNodeInfo? {
        if (nodesByVirtualId.isEmpty()) {
            refreshSnapshot()
        }
        if (virtualViewId == HOST_VIEW_ID) {
            val info = AccessibilityNodeInfo.obtain(hostView)
            hostView.onInitializeAccessibilityNodeInfo(info)
            val root = nodesById[rootId]
            if (root != null) {
                for (childId in root.children) {
                    val child = nodesById[childId] ?: continue
                    info.addChild(hostView, child.virtualId)
                }
            }
            return info
        }
        val node = nodesByVirtualId[virtualViewId] ?: return null
        val info = AccessibilityNodeInfo.obtain(hostView, virtualViewId)
        info.packageName = hostView.context.packageName
        info.className = classNameForRole(node.role)
        info.contentDescription = node.label
        if (!node.value.isNullOrEmpty()) {
            info.text = node.value
        }
        info.isEnabled = node.enabled
        info.isFocusable = true
        info.isVisibleToUser = node.width > 0f && node.height > 0f
        info.isSelected = node.selected
        info.isAccessibilityFocused = node.focused
        info.isClickable = node.actions.contains("click")
        info.isEditable = node.actions.contains("set_value")

        val density = hostView.resources.displayMetrics.density
        val parentRect = Rect(
            (node.left * density).roundToInt(),
            (node.top * density).roundToInt(),
            ((node.left + node.width) * density).roundToInt(),
            ((node.top + node.height) * density).roundToInt(),
        )
        @Suppress("DEPRECATION")
        info.setBoundsInParent(parentRect)
        val loc = IntArray(2)
        hostView.getLocationOnScreen(loc)
        val screenRect = Rect(parentRect)
        screenRect.offset(loc[0], loc[1])
        info.setBoundsInScreen(screenRect)

        val parentVirt = node.parentId?.let { nodesById[it]?.virtualId } ?: HOST_VIEW_ID
        if (parentVirt == HOST_VIEW_ID) {
            info.setParent(hostView)
        } else {
            info.setParent(hostView, parentVirt)
        }
        for (childId in node.children) {
            val child = nodesById[childId] ?: continue
            info.addChild(hostView, child.virtualId)
        }
        info.addAction(AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS)
        if (node.actions.contains("click")) {
            info.addAction(AccessibilityNodeInfo.ACTION_CLICK)
        }
        if (node.actions.contains("set_value")) {
            info.addAction(AccessibilityNodeInfo.ACTION_SET_TEXT)
        }
        if (node.actions.contains("increment")) {
            info.addAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD)
            info.addAction(AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD)
        }
        return info
    }

    override fun findFocus(focus: Int): AccessibilityNodeInfo? {
        refreshSnapshot()
        val id = focusedNodeId ?: return createAccessibilityNodeInfo(HOST_VIEW_ID)
        val virt = nodesById[id]?.virtualId ?: HOST_VIEW_ID
        return createAccessibilityNodeInfo(virt)
    }

    override fun performAction(virtualViewId: Int, action: Int, arguments: Bundle?): Boolean {
        if (virtualViewId == HOST_VIEW_ID) {
            return hostView.performAccessibilityAction(action, arguments)
        }
        val engine = engineProvider()
        if (engine == 0L) return false
        val node = nodesByVirtualId[virtualViewId] ?: return false
        val textArg = arguments
            ?.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE)
            ?.toString()
            ?: ""
        val status = OpNative.nativeA11yPerformAction(engine, action, node.id, textArg)
        if (status == 0) {
            refreshSnapshot()
            return true
        }
        return false
    }

    @Suppress("DEPRECATION")
    private fun sendVirtualEvent(
        virtualViewId: Int,
        eventType: Int,
        contentChangeTypes: Int = 0,
        text: String? = null,
    ) {
        val parent = hostView.parent ?: return
        val event = AccessibilityEvent.obtain(eventType)
        event.packageName = hostView.context.packageName
        event.setSource(hostView, virtualViewId)
        if (contentChangeTypes != 0) {
            event.contentChangeTypes = contentChangeTypes
        }
        if (!text.isNullOrEmpty()) {
            event.text.add(text)
        }
        parent.requestSendAccessibilityEvent(hostView, event)
    }

    companion object {
        private fun virtualIdFor(nodeId: String): Int {
            val hash = nodeId.hashCode() and 0x7FFF_FFFF
            return if (hash == 0) 1 else hash
        }

        private fun classNameForRole(role: String): String = when (role) {
            "text" -> "android.widget.EditText"
            "image" -> "android.widget.ImageView"
            "button" -> "android.widget.Button"
            "group" -> "android.view.ViewGroup"
            else -> "android.view.View"
        }
    }
}
