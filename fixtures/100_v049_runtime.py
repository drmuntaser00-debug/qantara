from itertools import combinations


def combination_lists(n: int, k: int) -> list[list[int]]:
    return [list(x) for x in combinations(range(1, n + 1), k)]


def backtrack(candidates: list, path: list, answer: list, target: int, previous_index: int) -> None:
    if target == 0:
        answer.append(path.copy())
    else:
        for index in range(previous_index, len(candidates)):
            if target >= candidates[index]:
                path.append(candidates[index])
                backtrack(candidates, path, answer, target - candidates[index], index)
                path.pop(len(path) - 1)


def combination_sum(candidates: list, target: int) -> list:
    if not candidates:
        raise ValueError("Candidates list should not be empty")
    if any(x < 0 for x in candidates):
        raise ValueError("All elements in candidates must be non-negative")
    path = []
    answer = []
    backtrack(candidates, path, answer, target, 0)
    return answer


print(combination_lists(4, 0))
print(combination_lists(4, 2))
print(list(combinations([1, 2, 3], 0)))
print(combination_sum([2, 3, 5], 8))
print(combination_sum([2, 3, 6, 7], 7))
print(pow(10, -3))
print(10 ** -2)
d: dict[int, int] = {}
d[1] = 4
print(d[1], len(d))

mixed = []
mixed.append(())
mixed.append((1, 2))
print(mixed)
