from itertools import combinations


def create_all_state(
    increment: int,
    total_number: int,
    level: int,
    current_list: list[int],
    total_list: list[list[int]],
) -> None:
    if level == 0:
        total_list.append(current_list[:])
        return
    for i in range(increment, total_number - level + 2):
        current_list.append(i)
        create_all_state(i + 1, total_number, level - 1, current_list, total_list)
        current_list.pop()


def generate_all_combinations(n: int, k: int) -> list[list[int]]:
    if k < 0:
        raise ValueError("k must not be negative")
    if n < 0:
        raise ValueError("n must not be negative")
    result: list[list[int]] = []
    create_all_state(1, n, k, [], result)
    return result


def combination_lists(n: int, k: int) -> list[list[int]]:
    return [list(x) for x in combinations(range(1, n + 1), k)]


def push_all(dst: list[int], values: list[int]) -> None:
    for v in values:
        dst.append(v * v)


def fill_dict(d: dict[str, int], key: str, value: int) -> None:
    d[key] = value


def add_tag(tags: set[str], tag: str) -> None:
    tags.add(tag)


squares: list[int] = []
push_all(squares, [1, 2, 3])
print(squares)

counts: dict[str, int] = {"seed": 0}
fill_dict(counts, "a", 1)
fill_dict(counts, "b", 2)
print(counts["a"] + counts["b"], counts["seed"])

tags: set[str] = {"seed"}
add_tag(tags, "x")
add_tag(tags, "y")
print(sorted(tags))

print(generate_all_combinations(4, 2))
print(generate_all_combinations(5, 3))
print(generate_all_combinations(3, 1))
for n in range(1, 4):
    for k in range(1, 4):
        print(n, k, generate_all_combinations(n, k) == combination_lists(n, k))

tests = ((n, k) for n in range(1, 4) for k in range(1, 4))
total = 0
for n, k in tests:
    total = total + n * k
print(total)
for name in ("alpha", "beta"):
    print(name.upper())
