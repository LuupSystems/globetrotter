plugins {
    kotlin("jvm") version "2.5.0"
    application
}

repositories {
    mavenCentral()
}

dependencies {
    implementation("com.github.jknack:handlebars:4.6.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.12.0")
    testImplementation(kotlin("test"))
}

application {
    mainClass = "example.MainKt"
}

tasks.test {
    useJUnitPlatform()
}
