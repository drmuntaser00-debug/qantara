from functools import lru_cache


@lru_cache
def fib(n):
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)


@lru_cache
def greet(name):
    return "hi " + name


print(fib(10))
print(fib(30))
print(greet("sam"))
print(greet("sam"))
