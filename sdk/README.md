# MJ Hub SDK로 같은 번역 요청 보내기

[공급자 관리](../docs/provider-guide.md)에서 그룹 이름이 `translation`인 로컬 모델을 등록하고 품질 점수를 입력하세요. 아래 예제는 그 그룹에서 가장 높은 점수의 활성 버전을 선택합니다. 모델을 고정하려면 `llm:auto`를 `llm:translator` 같은 등록된 별칭으로 바꾸고 Kotlin에서는 `chat(prompt)`를 호출하세요.

모든 예제는 같은 장치에서 동작하는 허브와 허브용 세션 토큰을 사용합니다. 공급자 키는 허브에만 등록하세요. 허브 토큰으로 설정을 변경할 수 있으므로 공개 웹 번들에 포함하지 마세요.

## Kotlin · JDK 17 이상

[Gradle 설정](kotlin/README.md)을 참고하세요.

```kotlin
import mj.llm.LlmDriverManager

fun main() {
    val hub = LlmDriverManager.connect("llm:auto")
    println(hub.auto("こんにちは를 번역해 줘", "translation", "quality").text)
}
```

## TypeScript · Node.js

[hub.ts](typescript/hub.ts)를 프로젝트에 복사합니다. 아래 예제는 TypeScript를 직접 실행할 수 있는 Node.js 24 환경입니다.

```typescript
import { Hub } from "./hub.ts"
const hub = new Hub(process.env.MJ_HUB_TOKEN!)
console.log(await hub.chat("llm:auto", "こんにちは를 번역해 줘", {
  group: "translation", strategy: "quality"
}))
```

## Python 3

[mj_hub.py](python/mj_hub.py)를 실행 파일과 같은 디렉터리에 둡니다. 표준 라이브러리만 사용합니다.

```python
import os
from mj_hub import chat

print(chat("llm:auto", "こんにちは를 번역해 줘",
           token=os.environ["MJ_HUB_TOKEN"], group="translation", strategy="quality"))
```

## Swift · macOS

Xcode에서 [swift](swift/Package.swift) 디렉터리를 로컬 Swift 패키지로 추가하고 MJHub를 연결하세요. 허브가 실행되는 Mac에서 호출합니다.

```swift
import MJHub

func translate(token: String) async throws -> String {
    try await Hub(token: token).chat("llm:auto", "こんにちは를 번역해 줘",
                                    group: "translation", strategy: "quality")
}
```

새 SDK 세 개는 단일 텍스트 입력과 일반 텍스트 응답을 지원합니다. 외부 모델까지 허용하려면 TypeScript는 옵션에 `allowExternal: true`, Python은 `allow_external=True`, Swift는 group 앞에 `allowExternal: true`를 지정하세요. Kotlin은 연결 시 `allowExternal = true`를 설정합니다. 외부 허용 시 그룹에 있는 어느 외부 공급자든 선택될 수 있습니다.
