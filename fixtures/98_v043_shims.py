import urllib.parse
import threading


def work(x: int) -> None:
    print("work", x)


print(urllib.parse.quote("a b/c?d", safe="/"))
print(urllib.parse.quote_plus("a b&c"))
print(urllib.parse.unquote("a%20b%2Fc"))
print(urllib.parse.unquote_plus("a+b%26c"))
print(urllib.parse.urlencode({"a": "1 2", "b": "x&y"}))
p = urllib.parse.urlparse("https://user@example.com:8080/a/b;p?x=1&y=2#frag")
print(p.scheme, p.hostname, p.port, p.path, p.query, p.fragment)
lock = threading.Lock()
print(lock.acquire())
lock.release()
ev = threading.Event()
print(ev.is_set())
ev.set()
print(ev.is_set())
print(threading.current_thread().name)
t = threading.Thread(target=work, args=(7,))
t.start()
t.join()
