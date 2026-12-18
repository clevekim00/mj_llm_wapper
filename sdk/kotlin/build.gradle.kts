plugins { kotlin("jvm") version "2.2.21" }
repositories { mavenCentral() }
dependencies { implementation("com.fasterxml.jackson.core:jackson-databind:2.19.2") }
kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
java { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
val smokeTest by tasks.registering(JavaExec::class) {
    classpath = sourceSets["test"].runtimeClasspath
    mainClass.set("mj.llm.SmokeKt")
}
tasks.check { dependsOn(smokeTest) }
