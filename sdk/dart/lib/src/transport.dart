import 'package:http/http.dart' as http;

/// The raw result of one HTTP call: a status code and the response
/// body as text. Mirrors the `{status, body}` pair the PHP SDK's
/// injectable transport returns.
class HttpResponse {
  const HttpResponse({required this.statusCode, required this.body});

  final int statusCode;
  final String body;
}

/// Injectable HTTP transport — the Dart mirror of the callable the
/// PHP SDK's `Client` accepts as its `transport` option. Tests
/// substitute a fake that records requests and replays canned
/// responses; production code uses [HttpTransportImpl].
abstract class HttpTransport {
  Future<HttpResponse> send(
    String method,
    Uri url,
    Map<String, String> headers,
    String? body,
  );
}

/// The default transport, backed by `package:http`.
class HttpTransportImpl implements HttpTransport {
  HttpTransportImpl([http.Client? client]) : _client = client ?? http.Client();

  final http.Client _client;

  @override
  Future<HttpResponse> send(
    String method,
    Uri url,
    Map<String, String> headers,
    String? body,
  ) async {
    final request = http.Request(method, url);
    request.headers.addAll(headers);
    if (body != null) request.body = body;
    final streamed = await _client.send(request);
    final text = await streamed.stream.bytesToString();
    return HttpResponse(statusCode: streamed.statusCode, body: text);
  }
}
