def show(first, *, sep="|", **kw):
    out = str(first) + sep
    for k in kw:
        out = out + k + "=" + str(kw[k]) + sep
    return out


def total(base, **scores):
    s = base
    for k in scores:
        s += scores[k]
    return s


class Tag:
    def __init__(self, name):
        self.name = name

    def render(self, **attrs):
        out = "<" + self.name
        for k in attrs:
            out = out + " " + k + "=\"" + attrs[k] + "\""
        return out + ">"


print(show("a", b="B", c="C"))
print(show("a", sep="-", d="D"))
print(total(10, x=1, y=2, z=3))
print(Tag("div").render(a="1", b="2"))
