# 추론 엔진과 허브의 역할

[mj-llm의 실험 노트](https://github.com/clevekim00/mj-llm/blob/main/docs/local-inference-notes.md)에 제시된 후보를 다음처럼 나눕니다.

| 책임 | mj-llm | MJ LLM Wrapper |
|---|---|---|
| 실행 | 가중치와 런타임 관리, 입력 한도 검증 | 공통 API, 공급자별 호출과 오류 변환 |
| 기기 | 메모리와 처리량 실측, GPU·SSD 분산 적재 실험 | 예상 피크와 장치 정보로 후보 선별 |
| 문맥 | 토큰화와 생성 | 용어 전달, 최근 대화 선별, 예산 검증 |
| 모델 선택 | 단독 실행 및 호환성 확인 | 모델 별칭, 외부 전송 동의, 장애 전환 |
| Muse | 단독 CLI와 프로토콜 검증 | 비동기 HTTP 어댑터, 웹 등록과 통계 |

앱은 인물 관계와 용어를 선정하고 원문을 보관합니다. 번역 비교 화면과 검토 사유 표시는 앱에서 처리합니다. 허브의 메모리 추정은 엔진의 실제 실행 검사를 대체하지 않습니다. Muse의 가중치 배치도 Muse 서버가 관리합니다.

[문맥 관리](context-management.md) · [하드웨어 라우팅](hardware-routing.md) · [Muse 연결](muse.md)
