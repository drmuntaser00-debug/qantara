import io

buf = io.StringIO()
n = buf.write("hello")
buf.write(" ")
buf.write("world")
print(n)
print(buf.getvalue())
print(len(buf.getvalue()))

buf2 = io.StringIO("start")
buf2.write("-end")
print(buf2.getvalue())
