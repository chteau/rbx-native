# The player calls these from Rust, by name.
-keep class com.rbxnative.player.** { *; }

# Google's ads bring Room, which makes its databases by their class's name.
# Its own rule keeps the classes and, since Gradle's plugin 9, not what makes
# them: without this an app with ads ends as it starts.
-keep class * extends androidx.room.RoomDatabase { <init>(); }
