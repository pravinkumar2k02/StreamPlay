-keep class io.github.anilbeesetti.nextlib.media3ext.** { *; }
-dontwarn io.github.anilbeesetti.nextlib.media3ext.**
-keepclasseswithmembernames class * {
    native <methods>;
}
-keep class androidx.media3.decoder.VideoDecoderOutputBuffer { *; }
-keepattributes *Annotation*, InnerClasses
-keepclassmembers class com.streamplay.app.stream.StreamRequest { *; }
-keepclassmembers class com.streamplay.app.data.** { *; }
