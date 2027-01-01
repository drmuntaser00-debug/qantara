## v0.48.0 — 2027-01-01

### إصلاح الـpanic في generate_all_combinations
- الـparser كان بيتخلص من أي annotation فيها حاوية (list[list[int]]، dict[str, int]، set[str]، tuple[...]) في الإسناد المُعلَّم، فـ result: list[list[int]] = [] كان result بيخرج List(QVal) وبعدين النداء create_all_state(..., result) يُرفض (argument 'total_list' ... has type List(QVal), expected List(List(Int))) ويتحول stub يـpanic وقت التشغيل. الـannotation الكاملة بتتحفظ الآن (capture_annotation)، ومع annot_ty_for و merge_decl_ty الـannotation بتاخد الأولوية لو أدق من الاستنتاج.
- تمرير القوائم والقواميس والمجموعات by-reference: src/types/mut_params.rs يحدد لكل معامل بيتعدل في مكانه (مباشرة أو عبر نداء دالة/ميثود أخرى) فيتحول التوقيع لـ &mut T والنداءات بـ &mut (أو متغير مؤقت) — فتعديل total_list.append(...) بقى ظاهر للمستدعي زي بايثون. و Expr::Name للمعاملات دي بيطلع (*name) عشان len و__qtruthy و__qrepr تشتغل، مع impl QRepr/QTruth لـ &mut T ونسخ القيمة عند return.
- itertools.combinations(iterable, r) بقى يقبل r متغير (يرجع List[List[elem]]) بدل ما يشترط 2 أو 3 حرفيًا.
- for ... in على tuple متجانس (tests = ((n, k) for ...)) بقى يُعتبر iterable.
- تحويلات وقت الإسناد المُعلَّم: dict حرفي مختلط int/float لـ dict[str, float].
- محليًا: TheAlgorithms/Python 1,608 متحوّل و cargo check بصفر أخطاء (كانت 47)، و backtracking/all_combinations.py يطابق python3 بالبايت (fixture 99_v048_annotations.py واختبار tests/v048.rs).

### تصنيف الاستيرادات في report.json
- كل عنصر في third_party بقى له category: "third-party" (numpy، matplotlib، scipy، cv2، sklearn…) أو "test-only" (doctest، pytest، _pytest، unittest، timeit، pprint، hypothesis، mock، coverage).
- __future__ بيتجاهل تمامًا ولا يتسجل ولا يتعد.
- summary.third_party = third-party فقط، و summary.third_party_test_only = test-only. ورسالة CLI: N third-party import(s) and M test-only import(s) recorded in report.json (__future__ imports are ignored).
- أرقام TheAlgorithms/Python: من 1,622 كلها third-party ← 483 third-party + 847 test-only (doctest 770، timeit 33، pytest 20، unittest 14، pprint 10) + 0 لـ __future__.

### اختبارات
- tests/v048.rs (اختباران: تشغيل برنامج backtracking ومقارنته ببايثون، وتصنيف report.json) و fixtures/99_v048_annotations.py مع سطر golden.

