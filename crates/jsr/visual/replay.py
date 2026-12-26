#!/usr/bin/env python3
"""Replay the exact Letter assets in a local WebKit window with a scripted engine.

This is a geometry and behavior check, not an engine or native handoff test.
The fixture uses no personal paths and never needs network access.
"""
import argparse
import json
from pathlib import Path
import subprocess
import sys
from urllib.parse import urlsplit

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("GdkX11", "3.0")
gi.require_version("WebKit2", "4.1")
gi.require_version("Soup", "3.0")
from gi.repository import GdkX11, Gio, GLib, Gtk, Soup, WebKit2  # noqa: E402

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("assets", type=Path, help="directory containing Letter's index.html, CSS, JS and fonts")
parser.add_argument("output", type=Path, help="a new directory for the report and PNGs")
parser.add_argument("--reduced-motion", action="store_true")
args = parser.parse_args()
args.output.mkdir(mode=0o700)
names = {
    "/": ("index.html", "text/html"),
    "/letter.css": ("letter.css", "text/css"),
    "/letter.js": ("letter.js", "text/javascript"),
    "/help.js": ("help.js", "text/javascript"),
    "/background.js": ("background.js", "text/javascript"),
    "/model-tools.js": ("model-tools.js", "text/javascript"),
    "/text.otf": ("fonts/Inter-Regular.otf", "font/otf"),
    "/medium.otf": ("fonts/Inter-Medium.otf", "font/otf"),
    "/strong.otf": ("fonts/Inter-SemiBold.otf", "font/otf"),
    "/book.ttf": ("fonts/IBMPlexSerif-Regular.ttf", "font/ttf"),
    "/title.ttf": ("fonts/IBMPlexSerif-Medium.ttf", "font/ttf"),
}
assets = {path: ((args.assets / name).read_bytes(), mime) for path, (name, mime) in names.items()}
replay = Path(__file__).with_name("replay.js").read_text(encoding="utf-8")
prefix = f"window.expectReduced = {json.dumps(args.reduced_motion)};\n"
script = "window.auditRequests=[]; window.ipc={postMessage:s=>window.auditRequests.push(JSON.parse(s))};"
origin = "replay://letter/"
report = {"reduced_motion": args.reduced_motion, "cases": []}


def reply(req, data, mime):
    stream = Gio.MemoryInputStream.new_from_bytes(GLib.Bytes.new(data))
    response = WebKit2.URISchemeResponse.new(stream, len(data))
    response.set_content_type(mime)
    headers = Soup.MessageHeaders.new(Soup.MessageHeadersType.RESPONSE)
    headers.append("Content-Security-Policy",
                   "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; "
                   "font-src 'self'; img-src data:; connect-src 'none'; frame-src 'none'; "
                   "object-src 'none'; form-action 'none'; base-uri 'none'")
    response.set_http_headers(headers)
    req.finish_with_response(response)


def local(req):
    url = urlsplit(req.get_uri())
    if url.netloc != "letter" or url.path not in assets or url.query:
        return reply(req, b"Unavailable", "text/plain")
    return reply(req, *assets[url.path])


context = WebKit2.WebContext.new_ephemeral()
context.register_uri_scheme("replay", local)
context.get_security_manager().register_uri_scheme_as_local("replay")
context.get_security_manager().register_uri_scheme_as_secure("replay")
settings = Gtk.Settings.get_default()
if settings is None:
    sys.exit("Open on a private X11 display with Gtk 3 and WebKitGTK 4.1.")
settings.set_property("gtk-enable-animations", not args.reduced_motion)
manager = WebKit2.UserContentManager()
manager.register_script_message_handler("audit")
manager.add_script(WebKit2.UserScript.new(script, WebKit2.UserContentInjectedFrames.TOP_FRAME,
                                         WebKit2.UserScriptInjectionTime.START, None, None))
view = WebKit2.WebView(web_context=context, user_content_manager=manager)
window = Gtk.Window(title="Letter development replay")
window.set_default_size(1120, 830)
window.add(view)


def fail(reason):
    report["error"] = str(reason)
    Gtk.main_quit()


def evaluate(script):
    def done(widget, res, *_):
        try:
            widget.evaluate_javascript_finish(res)
        except GLib.Error as e:
            fail(e)
    view.evaluate_javascript(script, -1, None, None, None, done, None)


def loaded(widget, event):
    if event == WebKit2.LoadEvent.FINISHED and widget.get_uri() == origin:
        evaluate(prefix + replay + "\n; 'started'")


def allow_only_fixture(_view, decision, kind):
    if kind == WebKit2.PolicyDecisionType.NAVIGATION_ACTION:
        if decision.get_navigation_action().get_request().get_uri() != origin:
            decision.ignore()
            return True
    if kind == WebKit2.PolicyDecisionType.NEW_WINDOW_ACTION:
        decision.ignore()
        return True
    return False


def command(_manager, result):
    try:
        msg = json.loads(result.get_js_value().to_string())
        kind = msg["kind"]
        if kind == "case":
            report["cases"].append({k: v for k, v in msg.items() if k != "kind"})
            print("PASS" if msg["pass"] else "FAIL", msg["name"], msg["detail"], flush=True)
        elif kind == "shot":
            name = msg["name"]
            if not name or any(ch not in "abcdefghijklmnopqrstuvwxyz0123456789-" for ch in name):
                raise ValueError(f"Bad screenshot name: {name!r}")
            wid = GdkX11.X11Window.get_xid(window.get_window())
            subprocess.run(["import", "-window", str(wid), str(args.output / (name + ".png"))],
                           check=True, timeout=5)
            evaluate("window.auditResume(); 'resumed'")
        elif kind == "resize":
            size = tuple(msg["size"])
            if size not in ((1120, 830), (420, 360)):
                raise ValueError(f"Bad viewport: {size!r}")
            window.resize(*size)
            evaluate("window.auditResume(); 'resumed'")
        elif kind == "done":
            Gtk.main_quit()
        elif kind == "error":
            fail(msg["detail"])
        else:
            raise ValueError(f"Bad replay action: {kind!r}")
    except (ValueError, KeyError, OSError, subprocess.SubprocessError) as e:
        fail(e)


def expired():
    fail("Replay timed out.")
    return GLib.SOURCE_REMOVE


view.connect("decide-policy", allow_only_fixture)
view.connect("load-changed", loaded)
manager.connect("script-message-received::audit", command)
window.connect("destroy", lambda *_: fail("Replay window closed."))
window.show_all()
view.load_uri(origin)
GLib.timeout_add_seconds(38, expired)
Gtk.main()
report["passed"] = bool(report["cases"]) and all(c["pass"] for c in report["cases"]) and "error" not in report
(args.output / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
if "error" in report:
    print(report["error"], file=sys.stderr)
sys.exit(0 if report["passed"] else 1)
