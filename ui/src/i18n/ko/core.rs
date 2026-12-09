//! Korean. `(English text, translation)`; a text that is not here shows in
//! English. Keep the `{name}` parts of a text as they are.

pub const TABLE: &[(&str, &str)] = &[
    ("Overview", "개요"),
    ("Records", "기록"),
    ("Sessions", "세션"),
    ("Projects", "프로젝트"),
    ("main", "메인"),
    ("backup {n}", "백업 {n}"),
    ("switched off by hand", "수동으로 꺼짐"),
    ("did not answer", "응답 없음"),
    (
        "Saved. The service took the key but could not answer now: {why}",
        "저장했어요. 서비스가 키를 받았지만 지금은 응답하지 못했어요: {why}",
    ),
    ("the service gave no answer (is its key saved?)", "서비스가 응답하지 않았어요(키가 저장되어 있나요?)"),
    ("the second opinion is not set up", "두 번째 의견이 설정되지 않았어요"),
    ("no model of this space has that name", "이 공간에는 그 이름의 모델이 없어요"),
];
