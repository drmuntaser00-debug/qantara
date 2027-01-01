## ما الجديد في v0.48.0

- **إصلاح جذري للـpanic**: الـannotations الكاملة للحاويات (list[list[int]]، dict[str, int]، set[str]) بتتحفظ بدل ما تتمسح في الـparser، فـ generate_all_combinations وأشباهها بتتحول كود حقيقي بدل stub؛ و list/dict/set بتتمرر &mut للدوال اللي بتعدل فيها فالتعديل يبان للمستدعي زي بايثون.
- itertools.combinations(..., r) يقبل r متغير، و for على tuple متجانس.
- **report.json**: عناصر third_party فيها category (third-party / test-only)، و __future__ متجاهل تمامًا، و summary فيه third_party و third_party_test_only؛ أرقام TheAlgorithms: 483 third-party و 847 test-only بدل 1,622.
- اختبارات: tests/v048.rs و fixtures/99_v048_annotations.py.

