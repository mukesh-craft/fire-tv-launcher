package com.example.firetvlauncher

import org.junit.Assert.*
import org.junit.Test

class AppLibraryTest {
    private val apps = listOf(AppInfo("tv.a","News",1), AppInfo("tv.b","Sports",2), AppInfo("tv.c","Music",3))

    @Test fun orderAndPinsSurviveRestart() {
        val state = AppLibrary().move("tv.c","tv.a",apps).togglePin("tv.b")
            .rename("tv.b"," Live ").categorize("tv.b","Games").launched("tv.b")
        val restored = AppLibrary.restore(state.encode(),null)
        assertEquals(state, restored)
        assertEquals(listOf("Live","Music","News"), restored.arrange(apps).map { it.label })
        assertEquals(listOf("Music","News","Sports"), restored.togglePin("tv.b").rename("tv.b","").arrange(apps).map { it.label })
        assertEquals(state, state.move("tv.b","tv.c",apps))
    }

    @Test fun unavailableAppsDoNotReappearInResults() {
        val state = AppLibrary().togglePin("tv.b").launched("tv.a").launched("tv.b").launched("tv.a")
        val available = apps.filterNot { it.packageName == "tv.b" }
        assertEquals(listOf(apps[0]),state.recentApps(available))
        assertEquals(available, state.arrange(available))
        assertEquals(apps[1], state.arrange(available + apps[1]).first())
        assertEquals(state,state.move("tv.missing","tv.a",apps))
        assertEquals(listOf(apps[0],apps[1]),state.recentApps(apps))
    }

    @Test fun searchByNameAndPackage() {
        val list = AppLibrary().rename("tv.a","Café").arrange(apps)
        assertEquals(list.take(1),AppLibrary.search(list," CAFÉ "))
        assertEquals(list.takeLast(1),AppLibrary.search(list,"tv.C"))
        assertTrue(AppLibrary.search(list,"missing").isEmpty())
        assertTrue(AppLibrary.search(list,"\n").isEmpty())
        assertSame(list,AppLibrary.search(list,"  "))
    }

    @Test fun partialOrInvalidSnapshotFallsBackAsAUnit() {
        val saved = AppLibrary().togglePin("tv.a").rename("tv.a","Live")
        val json = saved.encode()
        for (invalid in listOf(json.take(json.length/2), json.replace("tv.a","bad/path"), "{}")) {
            assertEquals(saved, AppLibrary.restore(invalid,json))
            assertEquals(AppLibrary(), AppLibrary.restore(invalid,null))
        }
    }
}
