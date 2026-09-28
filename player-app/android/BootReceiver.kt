package com.crosswind.player

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

// Opens the player when the device starts. Newer Android versions only allow this when the app
// has the "Display over other apps" permission, which the user guide covers.
class BootReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (intent.action == Intent.ACTION_BOOT_COMPLETED) {
      context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
  }
}
