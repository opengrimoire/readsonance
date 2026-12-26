package org.opengrimoire.readsonance

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.util.Log

/** What the system shows about the music, and what the app wants from it. */
internal data class ShownMusic(
  val title: String?,
  val artist: String?,
  val album: String?,
  val state: State,
  val sound: Sound,
) {
  enum class State { PLAYING, SILENT, PAUSED }

  /** Whether other apps must be silent. */
  enum class Sound { TAKE, KEEP, LEAVE }
}

/** What the person or the system did. The Rust code decides what it means. */
internal enum class MusicEvent(val text: String) {
  PLAY("play"),
  PAUSE("pause"),
  NEXT("next"),
  SOUND_LOST("sound-lost"),
  SOUND_AWAY("sound-away"),
  SOUND_BACK("sound-back"),
  UNPLUGGED("unplugged"),
}

/**
 * Keeps the music alive while the screen is off, and joins it with the controls of the system.
 *
 * It does not play anything. The Rust code has the player, and tells this service what to show.
 */
class MusicService : Service() {
  private lateinit var session: MediaSession
  private lateinit var audio: AudioManager
  private lateinit var awake: PowerManager.WakeLock
  private var hasSound = false

  private val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
    .setAudioAttributes(
      AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
        .build(),
    )
    // A track can start during a call. The system then says when the call ends.
    .setAcceptsDelayedFocusGain(true)
    .setOnAudioFocusChangeListener(::soundChanged, Handler(Looper.getMainLooper()))
    .build()

  /** The headphones are gone, so the music would come out of the speaker. */
  private val unplugged = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = tell(MusicEvent.UNPLUGGED)
  }

  override fun onCreate() {
    super.onCreate()
    audio = getSystemService(AudioManager::class.java)
    awake = getSystemService(PowerManager::class.java)
      .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "readsonance:music")
    awake.setReferenceCounted(false)
    session = MediaSession(this, "music").apply {
      setCallback(object : MediaSession.Callback() {
        override fun onPlay() = tell(MusicEvent.PLAY)
        override fun onPause() = tell(MusicEvent.PAUSE)
        override fun onStop() = tell(MusicEvent.PAUSE)
        override fun onSkipToNext() = tell(MusicEvent.NEXT)
      })
      isActive = true
    }
    getSystemService(NotificationManager::class.java).createNotificationChannel(
      NotificationChannel(
        CHANNEL,
        getString(R.string.music_channel),
        NotificationManager.IMPORTANCE_LOW,
      ).apply { setShowBadge(false) },
    )
    registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    running = this
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val music = shown
    if (music == null) {
      stopSelf()
      return START_NOT_STICKY
    }
    val event = MusicEvent.entries.find { it.text == intent?.action }
    if (event == null) show(music) else tell(event)
    return START_NOT_STICKY
  }

  override fun onBind(intent: Intent?): IBinder? = null

  /** The person closed the app. The music belongs to the reading, so it ends too. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    stopSelf()
    Process.killProcess(Process.myPid())
  }

  override fun onDestroy() {
    if (running === this) running = null
    unregisterReceiver(unplugged)
    leaveSound()
    awake.release()
    session.release()
    super.onDestroy()
  }

  private fun show(music: ShownMusic) {
    session.setMetadata(
      MediaMetadata.Builder()
        .putString(MediaMetadata.METADATA_KEY_TITLE, titleOf(music))
        .putString(MediaMetadata.METADATA_KEY_ARTIST, music.artist)
        .putString(MediaMetadata.METADATA_KEY_ALBUM, music.album)
        .build(),
    )
    val isPaused = music.state == ShownMusic.State.PAUSED
    session.setPlaybackState(
      PlaybackState.Builder()
        .setActions(
          PlaybackState.ACTION_PLAY or
            PlaybackState.ACTION_PAUSE or
            PlaybackState.ACTION_PLAY_PAUSE or
            if (canSkip(music)) PlaybackState.ACTION_SKIP_TO_NEXT else 0,
        )
        .setState(
          if (isPaused) PlaybackState.STATE_PAUSED else PlaybackState.STATE_PLAYING,
          PlaybackState.PLAYBACK_POSITION_UNKNOWN,
          if (isPaused) 0f else 1f,
        )
        .build(),
    )
    try {
      startForeground(
        NOTIFICATION,
        notificationOf(music, isPaused),
        ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK,
      )
    } catch (error: IllegalStateException) {
      // The system refuses it when the app is not on the screen. The next change tries again.
      Log.w(TAG, "The music cannot continue in the background", error)
    }
    when (music.sound) {
      ShownMusic.Sound.TAKE -> takeSound()
      ShownMusic.Sound.KEEP -> {}
      ShownMusic.Sound.LEAVE -> leaveSound()
    }
    if (music.state == ShownMusic.State.PLAYING) awake.acquire() else awake.release()
  }

  private fun notificationOf(music: ShownMusic, isPaused: Boolean): Notification {
    val app = PendingIntent.getActivity(
      this,
      0,
      Intent(this, MainActivity::class.java),
      PendingIntent.FLAG_IMMUTABLE,
    )
    val toggle = if (isPaused) {
      button(MusicEvent.PLAY, R.drawable.ic_play, R.string.play)
    } else {
      button(MusicEvent.PAUSE, R.drawable.ic_pause, R.string.pause)
    }
    val buttons = listOfNotNull(
      toggle,
      if (canSkip(music)) button(MusicEvent.NEXT, R.drawable.ic_next, R.string.next) else null,
    )
    return Notification.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(titleOf(music))
      .setContentText(music.artist ?: music.album)
      .setContentIntent(app)
      .setCategory(Notification.CATEGORY_TRANSPORT)
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setShowWhen(false)
      .setOngoing(true)
      .setActions(*buttons.toTypedArray())
      .setStyle(
        Notification.MediaStyle()
          .setMediaSession(session.sessionToken)
          .setShowActionsInCompactView(*buttons.indices.toList().toIntArray()),
      )
      .build()
  }

  private fun button(event: MusicEvent, icon: Int, text: Int): Notification.Action {
    val intent = Intent(this, MusicService::class.java).setAction(event.text)
    val pending = PendingIntent.getService(this, 0, intent, PendingIntent.FLAG_IMMUTABLE)
    return Notification.Action.Builder(
      Icon.createWithResource(this, icon),
      getString(text),
      pending,
    ).build()
  }

  /** A silence has no track to skip. */
  private fun canSkip(music: ShownMusic): Boolean = music.state != ShownMusic.State.SILENT

  private fun titleOf(music: ShownMusic): String = music.title ?: getString(R.string.app_name)

  private fun takeSound() {
    if (hasSound) return
    when (audio.requestAudioFocus(request)) {
      AudioManager.AUDIOFOCUS_REQUEST_GRANTED -> hasSound = true
      AudioManager.AUDIOFOCUS_REQUEST_DELAYED -> tell(MusicEvent.SOUND_AWAY)
      else -> tell(MusicEvent.SOUND_LOST)
    }
  }

  private fun leaveSound() {
    audio.abandonAudioFocusRequest(request)
    hasSound = false
  }

  private fun soundChanged(change: Int) {
    when (change) {
      AudioManager.AUDIOFOCUS_GAIN -> {
        hasSound = true
        tell(MusicEvent.SOUND_BACK)
      }
      AudioManager.AUDIOFOCUS_LOSS -> {
        hasSound = false
        tell(MusicEvent.SOUND_LOST)
      }
      AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
        hasSound = false
        tell(MusicEvent.SOUND_AWAY)
      }
    }
  }

  private fun tell(event: MusicEvent) {
    listener?.invoke(event)
  }

  companion object {
    private const val TAG = "readsonance"
    private const val CHANNEL = "music"
    private const val NOTIFICATION = 1

    /** All of this is used only on the main thread. */
    private var running: MusicService? = null
    private var shown: ShownMusic? = null
    internal var listener: ((MusicEvent) -> Unit)? = null

    /** Shows the music, and starts the service when it does not run. */
    internal fun show(context: Context, music: ShownMusic) {
      shown = music
      running?.show(music) ?: context.startService(Intent(context, MusicService::class.java))
    }

    /**
     * Shows the music again when the app is on the screen. The system refuses to start the service in
     * the background.
     */
    internal fun showAgain(context: Context) {
      val music = shown ?: return
      try {
        show(context, music)
      } catch (error: IllegalStateException) {
        Log.w(TAG, "The system does not show the music", error)
      }
    }

    /** Removes the music from the system. */
    internal fun hide(context: Context) {
      shown = null
      // The system ends the service later. Until then, new music needs a new one.
      running = null
      context.stopService(Intent(context, MusicService::class.java))
    }
  }
}
