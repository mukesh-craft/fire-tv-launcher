package com.example.firetvlauncher

import org.json.JSONArray
import org.json.JSONObject

// Package identities survive label changes, upgrades and temporary unavailability.
// Hidden apps use the launcher's existing preference shared with Settings and Rust.
internal data class AppLibrary(
    val pinned: Set<String> = emptySet(),
    val order: List<String> = emptyList(),
    val names: Map<String, String> = emptyMap(),
    val categories: Map<String, String> = emptyMap(),
    val recent: List<String> = emptyList()
) {
    fun arrange(installed: List<AppInfo>): List<AppInfo> {
        val rank = order.withIndex().associate { it.value to it.index }
        return installed.map { app -> names[app.packageName]?.let { app.copy(label = it) } ?: app }
            .sortedWith(compareBy<AppInfo> { it.packageName !in pinned }
                .thenBy { rank[it.packageName] ?: Int.MAX_VALUE })
    }

    fun togglePin(pkg: String) = copy(pinned = if (pkg in pinned) pinned - pkg else pinned + pkg)

    fun move(pkg: String, relativeTo: String, visible: List<AppInfo>): AppLibrary {
        val ids = visible.map { it.packageName }.toMutableList()
        val from = ids.indexOf(pkg)
        val to = ids.indexOf(relativeTo)
        if (from < 0 || to < 0 || (pkg in pinned) != (relativeTo in pinned)) return this
        ids.add(to, ids.removeAt(from))
        // Keep the slots of unavailable and hidden packages for later restoration.
        val active = ids.toSet()
        val next = ids.iterator()
        return copy(order = order.map { if (it in active) next.next() else it } + next.asSequence().toList())
    }

    fun rename(pkg: String, value: String) = copy(names = changed(names, pkg, value))
    fun categorize(pkg: String, value: String) = copy(categories = changed(categories, pkg, value))

    private fun changed(map: Map<String, String>, pkg: String, value: String): Map<String, String> {
        val text = value.trim()
        require(text.length <= 48 && text.none { it.isISOControl() })
        return if (text.isEmpty()) map - pkg else map + (pkg to text)
    }

    fun launched(pkg: String) = copy(recent = (listOf(pkg) + (recent - pkg)).take(12))

    fun recentApps(visible: List<AppInfo>): List<AppInfo> {
        val installed = visible.associateBy { it.packageName }
        return recent.mapNotNull { installed[it] }
    }

    fun encode(): String = JSONObject().put("version", 1)
        .put("pins", JSONArray(pinned)).put("order", JSONArray(order))
        .put("names", JSONObject(names)).put("categories", JSONObject(categories))
        .put("recent", JSONArray(recent)).toString()

    companion object {
        const val KEY = "library.v1"
        const val PREVIOUS = "library.previous.v1"
        private val packagePattern = Regex("[a-zA-Z0-9_]+(?:[.][a-zA-Z0-9_]+)*")
        fun validPackage(pkg: String) = pkg.length in 1..255 && packagePattern.matches(pkg)

        fun search(visible: List<AppInfo>, query: String): List<AppInfo> {
            if (query.length > 64 || query.any { it.isISOControl() }) return emptyList()
            val term = query.trim()
            if (term.isEmpty()) return visible
            return visible.filter { it.label.contains(term, true) || it.packageName.contains(term, true) }
        }

        // Only promote a complete, supported snapshot. Never combine fields from two revisions.
        fun decode(raw: String?): AppLibrary? {
            if (raw == null) return null
            return try {
                val json = JSONObject(raw)
                require(json.get("version") == 1)
                fun ids(key: String): List<String> {
                    val array = json.getJSONArray(key)
                    return List(array.length()) { (array.get(it) as String).also { pkg -> require(validPackage(pkg)) } }.distinct()
                }
                fun fields(key: String): Map<String, String> {
                    val obj = json.getJSONObject(key)
                    return obj.keys().asSequence().associateWith { pkg ->
                        require(validPackage(pkg))
                        val text = obj.get(pkg) as String
                        require(text.isNotBlank() && text.length <= 48 && text.none { it.isISOControl() })
                        text
                    }
                }
                AppLibrary(ids("pins").toSet(), ids("order"), fields("names"), fields("categories"), ids("recent").take(12))
            } catch (_: org.json.JSONException) {
                null
            } catch (_: IllegalArgumentException) {
                null
            } catch (_: ClassCastException) {
                null
            }
        }

        fun restore(current: String?, previous: String?) = decode(current) ?: decode(previous) ?: AppLibrary()
    }
}
