def bump(x):
    print("bump", x)
    return x

a = 5 or 10
print(a)
b = 0 or 10
print(b)
c = "" or "hi"
print(c)
d = "yes" and "no"
print(d)
e = "" and "no"
print(e)
f = [1, 2] or [3]
print(f)
empty = [1, 2][2:]
g = empty or [9, 8]
print(g)
h = 0.0 or 2.5
print(h)
i = 3.5 and 1.5
print(i)
j = 5 and 10
print(j)
k = 0 and 10
print(k)
m = 2 or bump(3)
print(m)
n = 0 and bump(4)
print(n)
o = 0 or bump(5)
print(o)
p = 1 or bump(6)
print(p)
q = True and False
print(q)
r = True or False
print(r)
s = False or True
print(s)
t = not 0
print(t)
u = not "x"
print(u)
if 0 or 5:
    print("if-truthy")
if "" and 3:
    print("never")
else:
    print("if-falsy")
x = 0
while x or False:
    print("never-while")
    x = 1
print(len(empty or [1, 2, 3]))
print(("a" or "b") + ("c" and "d"))
