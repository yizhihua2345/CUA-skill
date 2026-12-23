"""CUA-Skill 评测模块（Python 侧）。

对应《2-2 接口设计说明书》：
- IF-E01 评测运行接口 —— :func:`eval.runner.run_eval`
- IF-E02 统计接口     —— :func:`eval.metrics.compute_metrics`
- 自动判定           —— :func:`eval.judge.judge`（expect_json 规则）
- 失败样本归档        —— :func:`eval.archive.archive_failure`
"""