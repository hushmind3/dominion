#!/usr/bin/env python3
"""Demo desktop app for the computer-use benchmark.

A real GTK window with two consumer tasks on one screen:
shopping search (type a query, click 검색, read results) and
document writing (type a title, click 저장, file is written).
Driven exclusively through DOMINION's MCP computer tools by
scripts/computer-use-demo.mjs — no test hooks in the app itself.
"""
import os
import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib

GLib.set_prgname("dominion-mart")

CATALOG = {
    "키보드": "키보드 3개: 기계식 키보드 89,000원 / 무선 키보드 45,000원 / 게이밍 키보드 129,000원",
    "마우스": "마우스 2개: 무선 마우스 32,000원 / 게이밍 마우스 59,000원",
}


class Demo(Gtk.Window):
    def __init__(self):
        super().__init__(title="DOMINION 마트")
        self.set_default_size(640, 420)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        box.set_border_width(16)
        self.add(box)

        box.pack_start(Gtk.Label(label="쇼핑 검색", xalign=0), False, False, 0)
        self.query = Gtk.Entry()
        self.query.get_accessible().set_name("검색어")
        box.pack_start(self.query, False, False, 0)
        search = Gtk.Button(label="검색")
        search.connect("clicked", self.on_search)
        box.pack_start(search, False, False, 0)
        # Read-only entry, not a label: labels are pruned from the
        # accessibility snapshot, so the agent could not verify
        # the result — a real app must expose state accessibly.
        self.result = Gtk.Entry(text="결과 없음", editable=False)
        self.result.get_accessible().set_name("검색 결과")
        box.pack_start(self.result, False, False, 0)

        box.pack_start(Gtk.Label(label="문서 작성", xalign=0), False, False, 0)
        self.title = Gtk.Entry()
        self.title.get_accessible().set_name("문서 제목")
        box.pack_start(self.title, False, False, 0)
        save = Gtk.Button(label="저장")
        save.connect("clicked", self.on_save)
        box.pack_start(save, False, False, 0)
        self.saved = Gtk.Entry(text="저장 안 됨", editable=False)
        self.saved.get_accessible().set_name("저장 상태")
        box.pack_start(self.saved, False, False, 0)

    def on_search(self, _button):
        query = self.query.get_text().strip()
        self.result.set_text(CATALOG.get(query, f"{query} 0개: 찾는 상품이 없습니다"))

    def on_save(self, _button):
        title = self.title.get_text()
        path = os.environ.get("DEMO_SAVE_PATH", "/tmp/dominion-demo-doc.txt")
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(title)
        self.saved.set_text(f"저장됨: {title}")


window = Demo()
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
