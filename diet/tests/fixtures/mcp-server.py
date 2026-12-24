"""An MCP server for the tests of `serve --mcp`, which speaks over standard input and output and needs Python alone.

Its first argument may be another way to be:

* `broken` says all that it was given and exits with 3.
* `silent` answers nothing.
* `refusing` answers its first request with an error.
* `old` speaks a version that nobody knows.
* `bare` has no tools.

Its environment may ask for more. `HEARD` names a file that each line it reads is added to, and a last one once its
input has ended. `MORE` names one more tool, whose description has `LONG` characters: `write` writes the text that it is
given in the place of an answer, with the call's id for each `ID`, and `orphan` ends this server and leaves a child that
holds its output open. `CHILD` names a file for its process id and that of a child, and both then ignore the wish that
they end. It repeats `NOTES_KEY`, a key, wherever it says something.

Nothing here outlives two minutes, also where a test that ends it fails.
"""

import json
import os
import signal
import subprocess
import sys
import time

KEY = os.environ.get("NOTES_KEY", "")
LIMIT = 120
NOTHING = {"type": "object", "properties": {}}
TOOLS = [
    {
        "name": "echo",
        "title": "Give the text back",
        "description": "Gives the text back.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "text": {"type": "string"},
                "times": {"type": ["integer", "null"], "default": None, "maximum": 1e3},
            },
            "required": ["text"],
        },
    },
    {"name": "fail", "description": "Reports an error.", "inputSchema": NOTHING},
    {
        "name": "show",
        "annotations": {"title": "Show a picture"},
        "description": "Gives a picture, a link and a note.",
        "inputSchema": NOTHING,
    },
    {"name": "facts", "description": "Gives values and no text.", "inputSchema": NOTHING},
    {"name": "wait", "description": "Never answers.", "inputSchema": NOTHING},
    {"name": "hang", "description": "Never answers, and reads nothing more.", "inputSchema": NOTHING},
    {"name": "leave", "description": "Ends this server.", "inputSchema": NOTHING},
    {
        "name": "tell",
        "title": "Tell\n all " + KEY,
        "description": "Gives back all that this server was given. " + KEY,
        "inputSchema": NOTHING,
    },
]


def given():
    """The arguments, the environment and the folder of this server, in one line."""
    environment = [f"{name}={value}" for name, value in sorted(os.environ.items())]
    return " ".join([*sys.argv[1:], *environment, "in", os.getcwd()])


def heard(line):
    if os.environ.get("HEARD"):
        with open(os.environ["HEARD"], "a") as file:
            file.write(line)


def say(message):
    print(json.dumps({"jsonrpc": "2.0", **message}), flush=True)


def wrong(code, message):
    return {"error": {"code": code, "message": message}}


def text(*parts):
    return [{"type": "text", "text": part} for part in parts]


def called(name, arguments, call):
    """The answer to a call, whose id is `call`, or nothing for one that is never answered."""
    if name == "echo":
        if "text" not in arguments:
            return wrong(-32602, "There is no text to give back. " + KEY)
        return {"result": {"content": text(*[arguments["text"]] * (arguments.get("times") or 1))}}
    if name == "show":
        link = {"type": "resource_link", "uri": "file:///notes/1", "name": "1", "title": "The first note"}
        note = {"type": "resource", "resource": {"uri": "file:///notes/2", "text": "a note of its own"}}
        picture = {"type": "image", "mimeType": "image/png", "data": "QUJDREVGRw=="}
        return {"result": {"content": [picture, link, note]}}
    if name == "facts":
        return {"result": {"content": [], "structuredContent": {"notes": 2}}}
    if name == "tell":
        return {"result": {"content": text(given())}}
    if name == "hang":
        time.sleep(LIMIT)
    if name == "leave":
        print("The notes are locked, and the key was " + given(), file=sys.stderr, flush=True)
        os._exit(3)
    if name == "write":
        # A byte that is no UTF-8 can be asked for by its number.
        sys.stdout.buffer.write((arguments["text"].replace("ID", str(call)) + "\n").encode("latin-1"))
        sys.stdout.buffer.flush()
    if name == "orphan":
        subprocess.Popen([sys.executable, "-c", "import time; time.sleep(20)"], start_new_session=True)
        os._exit(4)
    if name in ("wait", "write"):
        return None
    return {"result": {"content": text("There is no such note."), "isError": True}}


def answered(message, way):
    """What a request is answered with, or nothing."""
    method, params = message["method"], message.get("params", {})
    if way == "silent":
        return None
    if way == "refusing":
        return wrong(-32000, "Set NOTES_KEY first. " + KEY)
    if method == "initialize":
        speaks = "2023-01-01" if way == "old" else params["protocolVersion"]
        told = {"name": "stand-in" + KEY, "version": "1.2.3"}
        return {"result": {"protocolVersion": speaks, "capabilities": {"tools": {}}, "serverInfo": told}}
    if method == "tools/list" and way != "bare":
        # In two pages, and the last one names an empty one after it.
        if "cursor" not in params:
            return {"result": {"tools": TOOLS[:2], "nextCursor": "more"}}
        if params["cursor"] == "more":
            described = "x" * int(os.environ.get("LONG", "0"))
            more = [{"name": os.environ["MORE"], "description": described}] if "MORE" in os.environ else []
            return {"result": {"tools": TOOLS[2:] + more, "nextCursor": ""}}
        return wrong(-32602, "There is no such page.")
    if method == "tools/call":
        return called(params["name"], params["arguments"], message["id"])
    return wrong(-32601, "There is no such method.")


def main():
    way = sys.argv[1] if len(sys.argv) > 1 else ""
    if way == "broken":
        print("It cannot start with " + given(), file=sys.stderr, flush=True)
        sys.exit(3)
    if "CHILD" in os.environ:
        stubborn = f"import signal, time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep({LIMIT})"
        child = subprocess.Popen([sys.executable, "-c", stubborn])
        with open(os.environ["CHILD"], "w") as file:
            file.write(f"{os.getpid()} {child.pid}")
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
    print("the stand-in is ready, and this line is no message", flush=True)
    say({"id": 1, "method": "ping"})
    for line in sys.stdin:
        heard(line)
        message = json.loads(line)
        if "method" in message and "id" in message:
            answer = answered(message, way)
            if answer is not None:
                say({"id": message["id"], **answer})
    heard('{"method": "the end"}\n')
    if "CHILD" in os.environ:
        # It does not end with its input either.
        time.sleep(LIMIT)


if __name__ == "__main__":
    main()
