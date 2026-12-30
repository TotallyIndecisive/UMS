package com.totallyindecisive.ums;

import java.io.BufferedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.security.cert.X509Certificate;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;
import javax.net.ssl.TrustManager;
import javax.net.ssl.X509TrustManager;

/**
 * Minimal implicit-FTPS client for Bambu printers (port 990, user "bblp",
 * password = LAN access code, self-signed certificate). Downloads one file.
 *
 * Bambu's FTP server, like vsftpd with require_ssl_reuse, only accepts a data
 * connection that resumes the control connection's TLS session. Java and
 * Android (Conscrypt) look up cached client sessions by host and port, so the
 * data connection runs over a socket that reports the control connection's
 * port, which makes the TLS stack offer the cached session.
 *
 * Plain Java (no Android imports), so it can be tested on a desktop JVM.
 */
public final class BambuFtps {
  private BambuFtps() {}

  /** What went wrong, with a short machine-readable code for the app. */
  public static final class FtpsException extends IOException {
    public final String code;

    public FtpsException(String code, String message) {
      super(message);
      this.code = code;
    }
  }

  /**
   * Tries each path in turn and saves the first one found to {@code dest}.
   * Returns the remote path that worked, or null if none of them exist.
   */
  public static String download(
      String host,
      int port,
      String user,
      String password,
      List<String> paths,
      File dest,
      int timeoutMs,
      long maxBytes)
      throws IOException {
    SSLSocketFactory factory = trustAll().getSocketFactory();
    SSLSocket control;
    try {
      Socket plain = new Socket();
      plain.connect(new InetSocketAddress(host, port), timeoutMs);
      plain.setSoTimeout(timeoutMs);
      control = (SSLSocket) factory.createSocket(plain, host, port, true);
      control.setUseClientMode(true);
      useSessionTickets(control);
      control.startHandshake();
    } catch (IOException e) {
      throw new FtpsException(
          "unreachable",
          "Couldn't open the printer's file server (port " + port + "): " + e.getMessage());
    }
    try {
      Control c = new Control(control);
      c.expect("greeting", 2);
      Reply r = c.send("USER " + user);
      if (r.code == 331) r = c.send("PASS " + password);
      if (r.code == 530) {
        throw new FtpsException("login", "The printer's file server refused the access code.");
      }
      if (r.code / 100 != 2) throw unexpected("login", r);
      c.sendExpect("PBSZ 0", 2);
      c.sendExpect("PROT P", 2);
      c.sendExpect("TYPE I", 2);
      for (String path : paths) {
        Reply pasv = c.send("PASV");
        if (pasv.code != 227) throw unexpected("pasv", pasv);
        int dataPort = passivePort(pasv.text);
        Socket plainData = new ControlPortSocket(port);
        plainData.connect(new InetSocketAddress(host, dataPort), timeoutMs);
        plainData.setSoTimeout(timeoutMs);
        Reply retr = c.send("RETR " + path);
        if (retr.code / 100 != 1) {
          plainData.close();
          if (retr.code == 550 || retr.code == 450) continue; // not there; try the next path
          throw unexpected("retr", retr);
        }
        long got;
        // Same host and port as the control connection, so the session is resumed.
        SSLSocket data = (SSLSocket) factory.createSocket(plainData, host, port, true);
        try {
          data.setUseClientMode(true);
          useSessionTickets(data);
          data.startHandshake();
          got = copy(data.getInputStream(), dest, maxBytes);
        } catch (IOException e) {
          data.close();
          Reply after = c.tryRead();
          if (after != null && after.code == 522) {
            throw new FtpsException(
                "reuse",
                "The printer wants the download to reuse the TLS session, and this phone's"
                    + " TLS stack did not: " + after.text);
          }
          throw new FtpsException("transfer", "The download broke off: " + e.getMessage());
        }
        data.close();
        Reply done = c.read();
        if (done.code / 100 != 2) {
          throw new FtpsException(
              done.code == 522 ? "reuse" : "transfer",
              "The printer ended the download with: " + done.text);
        }
        if (got == 0) continue;
        try {
          c.send("QUIT");
        } catch (IOException ignored) {
          // closing anyway
        }
        return path;
      }
      return null;
    } finally {
      try {
        control.close();
      } catch (IOException ignored) {
        // already closed
      }
    }
  }

  /**
   * Android's TLS stack (Conscrypt) leaves session tickets off unless asked,
   * and a ticket is one way a server can let the data connection resume the
   * session. Same call as android.net.ssl.SSLSockets.setUseSessionTickets,
   * made by reflection so this class also runs on a desktop JVM.
   */
  static void useSessionTickets(SSLSocket socket) {
    try {
      java.lang.reflect.Method m =
          socket.getClass().getMethod("setUseSessionTickets", boolean.class);
      m.setAccessible(true);
      m.invoke(socket, true);
    } catch (ReflectiveOperationException | RuntimeException ignored) {
      // Not Conscrypt (desktop JSSE uses tickets already) or not allowed.
    }
  }

  private static FtpsException unexpected(String step, Reply r) {
    return new FtpsException(step, "The printer's file server answered: " + r.text);
  }

  static int passivePort(String text) throws FtpsException {
    Matcher m = Pattern.compile("(\\d+),(\\d+),(\\d+),(\\d+),(\\d+),(\\d+)").matcher(text);
    if (!m.find()) throw new FtpsException("pasv", "Unexpected passive reply: " + text);
    return Integer.parseInt(m.group(5)) * 256 + Integer.parseInt(m.group(6));
  }

  private static long copy(InputStream in, File dest, long maxBytes) throws IOException {
    long total = 0;
    byte[] buf = new byte[64 * 1024];
    try (OutputStream out = new BufferedOutputStream(new FileOutputStream(dest))) {
      int n;
      while ((n = in.read(buf)) > 0) {
        total += n;
        if (total > maxBytes) {
          throw new FtpsException("too-big", "The print file is larger than " + maxBytes + " bytes.");
        }
        out.write(buf, 0, n);
      }
    }
    return total;
  }

  private static SSLContext trustAll() throws IOException {
    try {
      TrustManager[] all = {
        new X509TrustManager() {
          @Override
          public void checkClientTrusted(X509Certificate[] chain, String authType) {}

          @Override
          public void checkServerTrusted(X509Certificate[] chain, String authType) {}

          @Override
          public X509Certificate[] getAcceptedIssuers() {
            return new X509Certificate[0];
          }
        }
      };
      // The printer uses a self-signed certificate; the access code is the secret.
      SSLContext ctx = SSLContext.getInstance("TLS");
      ctx.init(null, all, new SecureRandom());
      return ctx;
    } catch (Exception e) {
      throw new IOException("TLS is not available: " + e.getMessage(), e);
    }
  }

  /**
   * A plain socket that reports the control connection's port as its own, so
   * the TLS layer on top of it finds (and resumes) the control session.
   */
  static final class ControlPortSocket extends Socket {
    private final int reportedPort;

    ControlPortSocket(int reportedPort) {
      this.reportedPort = reportedPort;
    }

    @Override
    public int getPort() {
      return isConnected() ? reportedPort : super.getPort();
    }
  }

  static final class Reply {
    final int code;
    final String text;

    Reply(int code, String text) {
      this.code = code;
      this.text = text;
    }
  }

  private static final class Control {
    private final Socket socket;
    private final InputStream in;
    private final OutputStream out;

    Control(Socket socket) throws IOException {
      this.socket = socket;
      this.in = socket.getInputStream();
      this.out = socket.getOutputStream();
    }

    Reply send(String line) throws IOException {
      out.write((line + "\r\n").getBytes(StandardCharsets.UTF_8));
      out.flush();
      return read();
    }

    void sendExpect(String line, int klass) throws IOException {
      Reply r = send(line);
      if (r.code / 100 != klass) throw unexpected(line.split(" ")[0].toLowerCase(), r);
    }

    void expect(String step, int klass) throws IOException {
      Reply r = read();
      if (r.code / 100 != klass) throw unexpected(step, r);
    }

    /** Reads a reply if one arrives within two seconds, else null. */
    Reply tryRead() {
      try {
        int old = socket.getSoTimeout();
        socket.setSoTimeout(2000);
        try {
          return read();
        } finally {
          socket.setSoTimeout(old);
        }
      } catch (IOException e) {
        return null;
      }
    }

    Reply read() throws IOException {
      String first = line();
      if (first.length() < 3) throw new FtpsException("protocol", "Odd reply: " + first);
      int code = Integer.parseInt(first.substring(0, 3));
      StringBuilder text = new StringBuilder(first);
      if (first.length() > 3 && first.charAt(3) == '-') {
        String end = first.substring(0, 3) + " ";
        String l;
        do {
          l = line();
          text.append('\n').append(l);
        } while (!l.startsWith(end));
      }
      return new Reply(code, text.toString());
    }

    private String line() throws IOException {
      ByteArrayOutputStream b = new ByteArrayOutputStream();
      int ch;
      while ((ch = in.read()) >= 0) {
        if (ch == '\n') break;
        if (ch != '\r') b.write(ch);
      }
      if (ch < 0 && b.size() == 0) {
        throw new FtpsException("closed", "The printer closed the file connection.");
      }
      return b.toString("UTF-8");
    }
  }
}
