# Muse Inference 연결

[mj-llm의 Muse 설치 안내](https://github.com/clevekim00/mj-llm/blob/main/docs/muse.md)에 따라 별도 서버를 준비하세요. 모델 크기와 장치 여유 메모리를 먼저 확인하세요. 허브에서 설치하거나 다운로드하지 않습니다.

1. Muse가 실행되는 Mac에서 `curl http://127.0.0.1:8000/v1/models`로 모델 ID를 확인합니다.
2. 허브의 **공급자 관리**에서 공급자 `muse`, 별칭 `translator`, 확인한 모델 ID를 입력합니다. API 키는 필요 없습니다. 하드웨어 전략을 쓰려면 그룹과 예상 피크도 지정하세요.
3. **연결 시험** 후 대화에서 `llm:translator`를 선택합니다. 허브는 매 요청마다 모델 목록에 ID가 있는지 확인한 후 대화 본문을 보냅니다.

환경변수로만 등록할 때는 다음처럼 실행합니다. 같은 별칭을 웹과 환경변수에 중복 등록하지 마세요.

```bash
MJ_MUSE_PORT=8000 MJ_HUB_ROUTES='{"translator":"llm:muse:glimmer_1_5"}' cargo run -- serve
```

기존 mj-llm 또는 Ollama 엔진과 함께 사용합니다. Muse는 127.0.0.1 전용이며 프록시와 리디렉션을 사용하지 않습니다. 텍스트 일반 응답, 최대 출력 500토큰, 응답당 1 MiB를 지원합니다. 스트리밍·이미지·도구·구조화 출력·임베딩은 지원하지 않습니다. Muse 서버에 대한 신뢰와 가중치 검증은 별도로 관리하세요. 실제 모델 속도와 번역 품질은 측정하지 않았습니다.
