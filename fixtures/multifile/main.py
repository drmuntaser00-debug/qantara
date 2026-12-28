import helper
from shapes import Box
from helper import repeat_text as rep

def run():
    print(helper.add(2, 3))
    print(rep("ab", 3))
    b = Box(3)
    print(b.volume())

if __name__ == "__main__":
    run()
