"""bose [list] | solo | connect NAME | disconnect NAME   (NAME: part of the device name)"""
import sys

from .headset import BmapError, NoHeadset, battery, labels, session

ALIASES = {"trenne": "disconnect", "verbinde": "connect"}


def main(argv):
    cmd = ALIASES.get(argv[0], argv[0]) if argv else "list"
    if cmd not in ("list", "solo", "connect", "disconnect") or (cmd in ("connect", "disconnect")) != (len(argv) == 2):
        print(__doc__)
        return 2
    with session() as (name, transport, manager):
        if cmd == "list":
            hosts = manager.hosts()
            text = labels(hosts)
            print("%s  battery %s %%" % (name, battery(transport)))
            for h in sorted(hosts, key=lambda h: (not h.this_host, not h.connected)):
                print("  [%s] %s%s" % ("x" if h.connected else " ", text[h.mac], "  (this computer)" if h.this_host else ""))
            return 0
        if cmd == "solo":
            done, failed = manager.solo()
            print("disconnected: %s" % (", ".join(h.name for h in done) or "nothing else was connected"))
            if failed:
                print("failed: %s" % ", ".join(h.name for h in failed))
            return 1 if failed else 0
        hosts = manager.hosts()
        text = labels(hosts)
        matches = [h for h in hosts if argv[1].lower() in text[h.mac].lower() and not h.this_host]
        if cmd == "disconnect":
            matches = [h for h in matches if h.connected] or matches
        if len(matches) != 1:
            print("'%s' matches %d devices: %s" % (argv[1], len(matches), ", ".join(text[h.mac] for h in matches)))
            return 1
        ok = getattr(manager, cmd)(matches[0].mac)
        print("%s %s: %s" % (cmd, text[matches[0].mac], "ok" if ok else "failed"))
        return 0 if ok else 1


def run():
    try:
        sys.exit(main(sys.argv[1:]))
    except (NoHeadset, BmapError) as e:
        sys.exit("bose: %s" % e)


if __name__ == "__main__":
    run()
